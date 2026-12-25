# Run a script as a durable job

Start Boxie on your machine, submit a shell script, crash the supervisor while
the script runs, and collect its result.

You need a Linux machine with a checkout, uv, Docker Engine and the Compose plugin.
Docker Desktop on macOS has not been tested. The first start compiles Shish inside Docker, which can take several
minutes. For the isolation that Boxie is designed around, register
[gVisor](https://gvisor.dev/docs/user_guide/install/) with Docker as `runsc`.
Without it the launcher prints a warning and uses Docker's default runtime, so
run only scripts you trust.

## Start Boxie

From the repository root:

```sh
uv run --locked sdev boxie up
```

This builds the images, creates private credentials and a database for this
worktree, and starts PostgreSQL, Temporal, the Boxie API and its supervisor. It
returns when the API is ready.

## Submit a script

Save this as `steps.sh`. It works for 30 seconds, saves a file and exits
with status 3.

```sh
for i in $(seq 30); do
  echo "step $i" >> "$BOXIE_OUTPUT/steps.txt"
  sleep 1
done
echo "finished $i steps"
exit 3
```

Submit it without waiting. The command prints the job ID.

```sh
uv run --locked sdev boxie run steps.sh --key first-run --detach
```

## Crash the supervisor

While the script is running, kill the supervisor and start a replacement.

```sh
uv run --locked sdev boxie restart --crash
```

The script continues in its own container. The new supervisor takes the job over
and records the result when the script ends.

## Collect the result

Pass the job ID that `run` printed.

```sh
uv run --locked sdev boxie wait JOB_ID --files result
```

The command prints `finished 30 steps`, saves `result/steps.txt` and exits with
the script's own status, 3. The file has 30 lines, one for each step, because
the script ran once.

Submitting `steps.sh` again with `--key first-run` returns the same job without
running the script again. A changed script under that key is refused. Omit `--key`
to run a script afresh. If a submission is interrupted, the client prints the key
that returns the same job.

## What a script can use

Scripts run in [Shish](../../shish/README.md) with Bash settings, as an
unprivileged user, on Ubuntu 24.04 with its standard text and file utilities and
`jq`. There is no network. Add `--input FILE` to send a file along; the script
reads it at `/opt/artifact/FILE`. Use `--directory DIR` to send a whole folder,
which keeps its layout under `/opt/artifact`.

Files written to `$BOXIE_OUTPUT` are kept with the result. Everything else in
the workspace is discarded when the job ends, unless the script runs in a
[saved box](boxes.md). Output and saved files share one
[size limit](execution.md#files-a-job-saves).

A job survives a supervisor restart on the same host. It does not survive losing
the host, its Docker containers or its database. If Boxie cannot establish what
happened, the client reports an unknown outcome and exits with 125. Check for side
effects before submitting such a script again. The
[recovery contract](execution.md#noninteractive-job-recovery) covers each case.

## Look around and clean up

| Command | Effect |
| --- | --- |
| `uv run --locked sdev boxie status` | Show the services |
| `uv run --locked sdev boxie logs` | Follow the service logs |
| `uv run --locked sdev boxie restart` | Stop the supervisor cleanly and start it again |
| `uv run --locked sdev boxie down` | Stop everything and delete this worktree's jobs, data and credentials |

After changing Boxie or Shish, run `up` again to rebuild. The same client works
with any Boxie deployment that offers the `shell` profile: set `BOXIE_URL` and
`BOXIE_TOKEN`, then use `uv run --package boxie boxie run steps.sh`.

[Boxie documentation](../README.md#documentation)
