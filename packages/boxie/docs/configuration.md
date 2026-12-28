# Configure Boxie processes

Configure the supervisor and API separately. Provision PostgreSQL and a native Linux/gVisor host using the [infrastructure guide](deployment.md)
before running these commands. Both endpoints must remain private.

## Start the supervisor

Use the root workspace and lockfile:

```sh
uv sync --all-packages
uv run --package boxie boxie-supervisor --config /etc/boxie/supervisor.json
```

An operator configuration file contains:

```json
{
  "data_dir": "/var/lib/boxie",
  "postgres_dsn_file": "/run/secrets/postgres-dsn",
  "profiles_file": "/etc/boxie/profiles.json",
  "credential_file": "/run/secrets/boxie-supervisor",
  "identity": {
    "installation_id": "b18283b1-dc32-46e7-8da5-7aa380043685",
    "host_id": "sandbox-1"
  },
  "bind_host": "127.0.0.1",
  "bind_port": 8091
}
```

### Identity and credentials

Generate a unique installation UUID once and preserve it with the data directory.
The credential is a separate supervisor-control secret, at least 16 printable ASCII
bytes, in a private regular file (mode `0600`). Consumer API credentials must not
be reused here. Access logging is disabled by the entry point; credentials are
never accepted in URLs.

### Sandbox runtime

Sandboxes run under gVisor. For local development on a Docker engine without
`runsc`, set `container_runtime` to `runc` in the supervisor JSON. Sandboxes then
share the host kernel, so run only code you trust. The supervisor logs a warning
at startup. Never use this setting on a deployed host.

### Capacity

`capacity` sets how many sandboxes can exist at once, from 1 to 64. The default is 8. A
sandbox counts from admission until Boxie confirms that its container is gone. Restart the
supervisor to apply a change. After a lower setting, sandboxes above it finish normally
and their slots then disappear. The slots belong to the database, so give each supervisor
its own database.

A sandbox can use one CPU and 512 MiB of memory, so 8 of them can need 4 GiB. Raise the
setting only when the host has that much memory to spare for each addition. With the
[Compose file](../../../infra/README.md), set `BOXIE_CAPACITY` instead.

The API's `job_policy` can divide the slots between consumers. `reserved_slots` keeps that
many for the consumers named in `priority_consumers` and must stay below `capacity`.
Otherwise every other consumer gets a 503 response.
`per_consumer_slots` limits how many every other consumer can hold and is not set by
default.

### Artifact storage budgets

Set `artifact_quota` in the supervisor JSON to limit ZIP staging and retained
artifacts. Each setting is a positive integer.

| Field | Default | Scope |
| --- | ---: | --- |
| `consumer_bytes` | 8 GiB (`8589934592`) | Each consumer |
| `total_bytes` | 16 GiB (`17179869184`) | Entire installation |
| `consumer_objects` | 256 | Each consumer |
| `total_objects` | 1024 | Entire installation |

An upload occupies one object and needs room for the compressed ZIP and the
expanded files while both are present. Once published, the object is charged for
its expanded file bytes. Keep the per-consumer limits below the installation
limits to leave capacity for other consumers. To fit two consumers using their
full budgets at the same time, set `total_bytes` to at least twice
`consumer_bytes` and `total_objects` to at least twice `consumer_objects`.
Allow disk headroom for filesystem overhead, Docker and other data on the same
volume when choosing these limits.

A lower quota blocks new uploads as needed while existing artifacts remain
available for use or retirement. Restart the supervisor to apply changes.
See [the database guide](database.md#artifact-storage-and-collection) for upgrade
and collection behavior.

### Saved box lifetime

`box_idle_days` in the supervisor configuration sets how long an unused
[saved box](boxes.md) is kept. The default is 30.

## Back up saved boxes

`boxie-box-backup` copies [saved boxes](boxes.md#copies-away-from-the-host) to storage away
from the host and restores them after a loss. It is a process of its own, because the
supervisor holds the Docker socket and needs no way out to the internet. It uses
[restic](https://restic.net), which encrypts the copies and uploads only what changed. The
Boxie image includes restic 0.20.0. Elsewhere, install that version or a newer one.

```sh
boxie-box-backup --dsn-file /etc/boxie/box-backup-dsn.secret --boxes-dir /var/lib/boxie/boxes \
  --repository s3:https://ACCOUNT.r2.cloudflarestorage.com/BUCKET \
  --password-file /etc/boxie/box-backup-password.secret \
  --credentials-file /etc/boxie/box-backup-storage.secret run
```

| Option | Meaning |
| --- | --- |
| `--dsn-file` | A connection to Boxie's database, preferably with the role below |
| `--boxes-dir` | The `boxes` directory in the supervisor's `data_dir`, writable |
| `--repository` | A restic repository address without a password in it, because other processes can see it. It is created on first use |
| `--password-file` | The password that encrypts the copies |
| `--credentials-file` | Optional storage keys, in the format of an AWS credentials file |

Only the owner may be able to read the secret files, so give them mode `0600`.

This process reaches the internet, so give it less access than the supervisor has. Mount only
`boxes`, not the rest of `data_dir`, which holds the approved profiles and the execution
journal. Create that directory with mode `0700` if a new host does not have it yet. Give the
process a database role of its own:

```sql
CREATE ROLE box_backup LOGIN PASSWORD '...';
GRANT CONNECT ON DATABASE boxie TO box_backup;
GRANT SELECT, INSERT, UPDATE ON boxes TO box_backup;
GRANT SELECT ON box_runs, box_copies TO box_backup;
```

Set `AWS_DEFAULT_REGION` when the storage needs a region, such as `auto` for Cloudflare R2.

- Keep the password somewhere other than this host too. Without it nobody can read the
  copies.
- Give each installation its own repository.
- Run one `run` process, as the same user as the supervisor. In a container it needs that
  directory, PostgreSQL and a network that reaches the storage. It needs no capabilities and
  never the Docker socket. Let it start again after a reboot, and update it together with the
  supervisor.
- Leave free disk space for one more box of the largest size. Each box is copied inside
  that directory first. A restore needs the full size of every box it brings back.
- Boxie keeps the newest copy of each box and one from each of the last seven days that
  have one. Until there are seven, it also keeps the first.
- To stop using copies for good, stop the process and run `UPDATE boxes SET copied = false`.
  Otherwise deleted boxes keep their records, because their copies still have to go.

When the storage cannot be used, the process logs `box_backups_unavailable`, keeps retrying
and repeats the message every hour. It logs `box_backups_recovered` afterwards. A box that
cannot be copied, for example because its file is missing, is logged as `box_backup_pending`
every hour. Logs leave out the box and the reason.

Run the same command with `list` instead of `run` to see them. It prints why the storage
cannot be used, or one line for each box with the time of its last copy, or `never`, and one
of these states:

| State | Meaning |
| --- | --- |
| `current` | The copy includes the last run |
| `waiting` | The last run ended less than an hour ago, and the copy is due |
| `in use` | A run has the box, so it is copied afterwards |
| `overdue` | The copy is more than an hour late |
| `failing, its files are missing` | [Restore](#restore-lost-boxes) the box |
| `not in the database` | Only a copy exists, for example after an older database was restored |

It exits with status 1 if the storage fails or any box is `overdue` or `failing`. Run it
regularly, because it also notices that the `run` process itself has stopped.

A process that was killed can leave a lock in the storage. Restoring and listing ignore it. New
copies can fail until it expires after 30 minutes.

### Restore lost boxes

On the same host or a new one:

1. Stop the API, the supervisor and the `run` process, or do not start them yet. Otherwise a
   run could start in a box before its files are back, and the supervisor could delete boxes
   that look unused in an older database.
2. Keep the old `installation_id` and `host_id` in the supervisor configuration. Without them
   a box that was in use stays in use forever.
3. Restore PostgreSQL from its own backup, if you have one, and [apply the
   migrations](database.md). Boxes come back without it too, but other records do not.
4. Run the command above with `restore` instead of `run`.
5. Start the supervisor and the API, then the `run` process.

The command restores every box whose files are missing. It keeps files that are on the host,
which are then copied again, and skips boxes that were deleted, so repeating it is safe. Run
it after every restore of PostgreSQL, even if no files were lost. It prints one line for each box
and exits with status 1 if any box failed. Add `--box ID` to restore only that box.

Files on the host are kept even if they are older than the copy, for example after the disk
was set back to a snapshot. To use the copy instead, move `ID.img` out of the `boxes` directory
before you restore.

A box that was in use when the PostgreSQL backup was made is restored too. The supervisor ends
that run once it finds that its container is gone, and the box is then free again.

A box that exists in PostgreSQL with neither files nor a copy is reported as
`failed, it has no copy`. This includes a box that was deleted after the PostgreSQL backup
was made. Delete it through the API. Files that belong to no known box, in PostgreSQL or in
the copies, are reported as failed too and stay where they are.

The consumer IDs in the API configuration must match the old ones, because each box belongs
to a consumer ID.

## Start the API

Run the separate consumer API without a Docker socket or artifact host mounts:

```sh
uv run --package boxie boxie-api --config /etc/boxie/api.json
```

Its operator configuration contains:

```json
{
  "supervisor_url": "http://boxie-supervisor:8091",
  "supervisor_credential_file": "/run/secrets/boxie-supervisor",
  "consumer_credential_files": {
    "example-consumer": "/run/secrets/consumer"
  },
  "job_policy": {
    "profile_grants": {"example-consumer": ["batch"]},
    "consumer_result_bytes": 268435456,
    "total_result_bytes": 1073741824,
    "consumer_downloads": 2,
    "total_downloads": 4
  },
  "release": "boxie",
  "identity": {
    "installation_id": "b18283b1-dc32-46e7-8da5-7aa380043685",
    "host_id": "sandbox-1"
  },
  "postgres_dsn_file": "/run/secrets/postgres-dsn",
  "request_timeout": 20,
  "bind_host": "127.0.0.1",
  "bind_port": 8090
}
```

### Saved box storage

`box_policy` in the API configuration bounds the disk that [saved boxes](boxes.md)
reserve. Each box takes its full size when it is first used. A dry run counts the size
of its box a second time toward `total_bytes` until its copy is deleted.

| Field | Default | Scope |
| --- | ---: | --- |
| `default_bytes` | 1 GiB | A box created without a size |
| `maximum_bytes` | 4 GiB | One box |
| `consumer_bytes` | 8 GiB | Each consumer |
| `total_bytes` | 16 GiB | Entire installation |

Set `total_bytes` below the space that artifacts, the database and Docker leave
free. Restart the API to apply changes.

### Consumer credentials and transport

Each credential is a private regular file with the same restrictions as the supervisor
secret. Consumer credentials must be unique and distinct from the supervisor secret.
The API resolves consumer identity from Bearer authentication and never accepts
consumer identity in a sandbox request body.

Grant each consumer the job profiles it may submit in `job_policy.profile_grants`.
An omitted consumer starts with no job profiles. Restart the API to apply a
grant change. Removing a grant prevents new submissions and preserves access to
previously accepted jobs and their results. On a configuration generator rerun,
omitting `--job-profile` preserves the current grants. Passing one or more
`--job-profile` arguments replaces the list for the selected `--consumer-id`.
To revoke the last grant, set that consumer's list to `[]` in `api.json` and
restart the API.

The example shows the default result budgets. PostgreSQL reserves the profile's
output limit for each pending job, then charges the actual combined stdout and
stderr bytes until the result is deleted. By default one consumer can reserve
256 MiB and all consumers combined can reserve 1 GiB. The API process allows
two simultaneous result downloads for one consumer and four in total. A slow
client holds its slot until the response finishes or the connection closes.

HTTP and WebSocket redirects are disabled for supervisor calls. HTTP control bodies
and responses are bounded to 64 KiB; uploads stream in chunks of at most 64 KiB
with an actual-byte ceiling of 512 MiB and a configured total request deadline.

## Default environment

Boxie owns one Ubuntu 24.04 Linux x86_64 environment with
[Shish](../../shish/README.md) in Bash mode, standard utilities
and built-in file fixtures. Uploaded files are mounted read-only at `/opt/artifact`, which is on PATH; built-in fixtures seed the
writable `/workspace`. Uploaded files never replace shell startup configuration.
Uploaded `echo`, `false`, `printf`, `pwd`, `test`, and `true` executables take
precedence over the shell's builtins. Workspace files remain non-executable.

### Choose the sandbox image

The operator installs the Boxie sandbox image using `BOXIE_SANDBOX_IMAGE`. The
internal profile file is not a consumer interface. It contains one `default`:

```json
{
  "default": {
    "image_digest": "registry.example/boxie-sandbox@sha256:1111111111111111111111111111111111111111111111111111111111111111",
    "commands": [["/opt/boxie/shell.sh"]],
    "env": {"TERM": ["xterm-256color"]},
    "artifact_target": "/opt/artifact"
  }
}
```

Replace the example image digest with the approved Boxie sandbox image. Local content-addressed
image IDs (`sha256:` plus 64 lowercase hex digits) are also accepted. Commands
are exact argument-vector allowlists; environment keys and values are allowlists.
The artifact mount must be a normalized path under `/opt/`. Optional `limits`
may lower the defaults but cannot increase them.

To let consumers run shell scripts, build the `job` target of the [sandbox Dockerfile](../sandbox/Dockerfile)
and add a `shell` profile with its digest. The `boxie` client submits exactly this
command:

```json
{
  "shell": {
    "image_digest": "registry.example/boxie-job@sha256:2222222222222222222222222222222222222222222222222222222222222222",
    "commands": [["/usr/local/bin/shish", "--bash", "--system-utilities", "/opt/artifact/run.sh"]],
    "env": {},
    "artifact_target": "/opt/artifact"
  }
}
```

A consumer granted this profile can run any script it uploads, within the
sandbox and its limits. For a single fixed program, use a profile such as `batch`
with an exact command entry such as
`["/usr/bin/wc", "-c", "/opt/artifact/input.txt"]`. Grant the profile in the API
configuration and give the consumer the profile ID and argument vector.
Job requests supply an owned artifact and use
the approved image environment. The profile's `limits.output_bytes` caps the
combined stored stdout, stderr and [saved files](execution.md#files-a-job-saves)
before base64 encoding.
Job profiles need `limits.pids` of at least 2 and `limits.nofile` of at least 9.
The capture program runs alongside the command and opens three pipes before launch.
Boxie rejects new jobs below either minimum with HTTP 422.

### Replace system files

A profile can show its sandboxes other contents for chosen system files, for
example to hide details of the host:

```json
{
  "files": {
    "/proc/cpuinfo": "processor : 0\nmodel name : Boxie\n",
    "/etc/os-release": "NAME=Boxie\n"
  }
}
```

The files are mounted read-only. A path must be under `/etc`, or be one of `cpuinfo`,
`diskstats`, `loadavg`, `meminfo`, `stat`, `swaps` and `uptime` in `/proc`. A profile
can replace up to 64 files. Their paths and text, encoded as JSON, are limited to 32 KiB
in total. A path that the image does not have is added. The contents belong to the admitted
snapshot, so a reload does not change a sandbox that already exists.

### Reload profiles

Send `SIGHUP` to validate and atomically reload all profiles. A failed reload keeps the last valid version.
Approved versions are retained by configuration hash, including across supervisor
restarts, so delayed requests can validate their original snapshot. Reloads never
change an admitted sandbox's image, command, environment, or limits.
