# How Boxie runs sandboxes

Boxie separates accepting a request from running its container. The API records
ownership and admission in PostgreSQL; the supervisor owns Docker, terminal
connections, and artifact files. Temporal coordinates work that must survive
retries and restarts.

This guide explains those execution and recovery guarantees. For client requests,
use the [consumer API](consumer-api.md); for process settings, use
[configuration](configuration.md).

- [Isolation and lifetime](#isolation-and-lifetime)
- [Noninteractive job recovery](#noninteractive-job-recovery)
- [Artifacts](#artifacts)
- [Private protocol](#private-protocol)
- [Embedded Temporal execution](#embedded-temporal-execution)
- [Native maintenance](#native-maintenance)
- [Ownership and retention](#ownership-and-retention)

## Isolation and lifetime

Containers run under gVisor (`runsc`) as user and group `65534:65534`. The root
filesystem and artifacts are read-only, networking is disabled, all capabilities
are dropped, and `no-new-privileges` is enabled. The admitted command replaces
the image entrypoint.

| Resource | Limit |
| --- | --- |
| RAM, including swap allowance | 512 MiB |
| CPU | One CPU |
| Processes | 256 PIDs |
| Open files | 1024 |
| `/workspace` tmpfs | 64 MiB |
| `/tmp` tmpfs | 16 MiB |
| Total terminal output | 16 MiB |

Both tmpfs mounts use `nosuid,nodev,noexec`. A run in a [saved box](boxes.md) has
the box's disk at `/workspace` instead. Programs stored there can be executed.

### Deadlines and shutdown

| Deadline | Default | Starts or resets when |
| --- | --- | --- |
| Absolute lifetime (`max_seconds`) | 3600 seconds | Creation is accepted, including provisioning time |
| Idle (`idle_seconds`) | 600 seconds | The sandbox becomes ready; resets after Docker accepts nonempty user-origin input |
| Disconnected (`disconnect_seconds`) | 120 seconds | The terminal disconnects |

Resize events, output, reads, and reconnect attempts do not reset idle time.
Cleanup operations are bounded and run independently, so an unresponsive container
cannot block other deadlines.

Terminals close when termination begins. Capacity slots and artifacts remain
reserved until Docker confirms deletion. An API restart does not stop the
supervisor. A supervisor restart leaves running jobs and open terminals alone.

### Recover after a crash

Before creating a container, Boxie saves its intent and uses `fsync` on both the
file and directory. Deterministic names and labels identify the installation,
host, sandbox, generation, consumer, artifact, and deadline.

Recovery cleans up only resources with matching ownership labels. It never deletes
every container on the Docker daemon. If another resource occupies the expected
name with different labels, Boxie leaves it for operator inspection.

Docker can finish a create request after the supervisor loses its connection.
A queued job waits for the original container. If it appears before the
deadline, the replacement can adopt it. If cleanup has begun, Boxie keeps the
slot and artifact reference until it can confirm removal. An unresolved create
can require operator investigation.

## Noninteractive job recovery

A running job keeps running while the supervisor restarts, whether the supervisor
stopped cleanly or crashed. The replacement takes the job over and records its
result. An authenticated app can rejoin the job by ID. This needs the same host,
its Docker containers, PostgreSQL data and supervisor volume. Losing any of them
can lose the job. The [job API](consumer-api.md#submit-a-job-and-retrieve-its-result) returns the
command's recorded outcome independently of the client connection.

| Interruption | Recovery under the original job ID |
| --- | --- |
| Before start authorization | A worker can continue the queued job under its original deadline and pinned profile when it can account for the earlier Docker create. |
| After authorization but before Docker starts the container | The client sees `outcome_unknown`. Boxie can issue start only once. |
| While the command runs, or after it finishes but before result commit | The replacement supervisor reads the job's log from the first byte and records the result. The command is not started again. |
| While no supervisor is available past the deadline | A command that finished keeps its result. If PostgreSQL or Docker is also unavailable when the supervisor returns, the job waits for them for up to 90 seconds. A command still running is removed and settles as `outcome_unknown`. |
| The log ends without a completion record | Boxie reads it again up to three times after the container exits, then settles the job as `outcome_unknown`, even if Docker reports exit code zero. |
| After result commit but before acknowledgement | The client can retrieve the recorded exit status and bounded output, including a nonzero exit. |

Admission pins the operator's lifetime policy, reserves the slot, artifact
reference and output budget, and records the job and outbox command in one
SQL transaction. The supervisor commits a one-time start authorization, then starts the container under the existing SQL
stop lock. Temporal redelivery must pass the same authorization check.
A live supervisor enforces the absolute
deadline and control lease. The lease ends a job after 90 seconds without
contact from Temporal or PostgreSQL. A restarted supervisor grants recovered
jobs a new 90 seconds. If the supervisor stays offline, the capture program
ends the job at about its original deadline. Idle and disconnect timers apply
only to terminals.

Boxie mounts a static Linux capture program read-only in the job container.
It launches the approved executable and reads its stdout and stderr separately.
It keeps output up to the profile's `output_bytes` limit and drains the rest.
After both pipes close, it adds the saved files and a completion record with
the byte counts and the command's exit code. The supervisor verifies the record
and Docker's exit status before publishing the result in one SQL transaction.

Docker's `local` logging driver holds that stream until Boxie deletes the
container, so job output rests on the host's disk under Docker's data directory
as well as in PostgreSQL. Terminals keep Docker logging disabled.

### Files a job saves

A job can write files to `/workspace/output`, also named by `BOXIE_OUTPUT`. When
the command exits, Boxie ends any processes it left behind and saves the regular
files as one ZIP with the result. Links, devices, pipes and empty directories
are skipped. The rest of the workspace is discarded. In a [saved box](boxes.md),
`BOXIE_OUTPUT` is `/output`, which starts empty for every job.

Files share the `output_bytes` limit with stdout and stderr, which are counted
first. Each file also uses 128 bytes plus twice its path length. If the files
do not fit, exceed 1000, nest deeper than 32 directories, cannot be read, or
have a name that is not UTF-8, Boxie saves none of them and sets
`files_omitted`. The exit code and output are still recorded.

On restart, the supervisor takes over running jobs in PostgreSQL before polling
Temporal. If PostgreSQL or Docker is unavailable then, workflow activities retry
the takeover. A reconnecting client can see the outcome while the next workflow task is pending.
`outcome_unknown` can precede physical cleanup. If repeating a side effect
matters, have the operator confirm the old container was removed and check the
external system before submitting another job. Operational logs and workflow
history carry identifiers and lifecycle facts. The command output is available
through the owner-authenticated result endpoint.

The [restart test](../tests/integration/test_job_recovery.py) kills the supervisor
at each boundary and checks an append counter outside the supervisor process.
It also stops the supervisor cleanly. A clean stop leaves a running job alone.
It removes a container that has not started, preserving the job and its
reservations for the replacement.
With Docker and the checksum-pinned `BOXIE_TEST_SERVER` described under
[verification](#verification), run it from the repository root.

```sh
uv run --locked pytest -m integration packages/boxie/tests/integration/test_job_recovery.py
```

The test fixture uses Docker's `runc` locally. The
[pull-request workflow](../../../.github/workflows/boxie-lifecycle.yml) runs the
same cases with `runsc`.

To verify the packaged amd64 and arm64 capture and terminal programs against their C
source, run the same reproducible build check as CI from the repository root.

```sh
uv run --no-project packages/boxie/sandbox/build-capture.py --check
```

## Terminal recovery

An open terminal keeps running while the supervisor restarts, whether the
supervisor stopped cleanly or crashed. A static program, mounted read-only, runs
as PID 1 in the container. It owns the PTY and keeps the latest 1 MiB or 4096
frames of numbered output in the container's memory. The replacement supervisor
attaches to it, collects that output and accepts clients again. While a
supervisor is attached, a command that prints faster than the supervisor reads
is slowed down, not cut.

| Interruption | What a reconnecting client finds |
| --- | --- |
| While the terminal is open | The same shell, with its variables, files and running commands. Output produced during the outage is replayed, or reported as a gap if it exceeded the retained amount. |
| While the terminal is still starting | The terminal ends with `supervisor_restart`. |
| The shell exits during the outage | The terminal ends with `exited`. Output from the outage is lost. |
| No supervisor is available past the absolute deadline | The program in the container ends the shell. |
| PostgreSQL or Docker is unavailable, or the journal cannot be written, when the supervisor returns | The supervisor keeps the terminal and retries for up to 90 seconds, then ends it with `control_plane_lost`. |
| Docker drops the attachment while the supervisor runs | A short pause. The supervisor attaches again and continues from the last sequence it received. A client that types or resizes during the pause may be disconnected and can reconnect. |

Nobody can type or reconnect during an outage, so the replacement restarts the
disconnect grace and allows at least that long before the idle deadline. It
never extends the absolute deadline. Idle time is not enforced while no
supervisor runs.

Terminal output is not written to disk. A container created before this program
was introduced has no PTY to rejoin, so its terminal ends at the first restart.

The [terminal restart test](../tests/integration/test_terminal_recovery.py) stops
and kills a supervisor under a connected client, then checks that a new client
reaches the same process. It needs the same setup as the job test.

```sh
uv run --locked pytest -m integration packages/boxie/tests/integration/test_terminal_recovery.py
```

## Artifacts

### Validate an upload

Boxie hashes the streamed ZIP bytes, checks the supplied SHA-256, and extracts
into an unpublished directory. It checks actual expanded sizes rather than
trusting sizes declared in the archive.

| Limit | Maximum |
| --- | --- |
| Compressed upload | 512 MiB |
| Total expanded bytes | 512 MiB |
| One member | 64 MiB |
| Regular files | 1024 |
| Central directory | 4 MiB |
| Central-directory entries, including directories | 2048 |

A bounded preflight scans the central directory before constructing the ZIP
parser. Advertised counts cannot bypass that scan. Classic ZIP and bounded ZIP64
metadata are accepted, with stored or deflate compression.

Uploads reject absolute paths, traversal, backslashes, duplicate normalized
names, links, devices, encrypted entries, and unsupported compression. Nested
text and executable files are both supported. Files receive mode `0555` to
remove unsafe permission bits; directories receive traversable permissions.
No consumer can select a host filesystem path.

### Publish and collect files

Publication atomically renames the extracted directory before committing SQL
metadata. If the commit outcome is uncertain, Boxie retains the bytes for
SQL-based reconciliation.

The periodic collector removes retired, unreferenced files and old unpublished
directories only after checking SQL. If SQL is unavailable, it deletes nothing.

An artifact UUID and digest are immutable. Repeating the same upload is idempotent;
a different digest returns 409. Both private HTTP APIs return 201 for new
publication and 200 for an exact retry.

Retirement is committed to PostgreSQL before acknowledgement and prevents new
admission. Physical files remain while a sandbox reference exists, including uncertain
creation or failed deletion. Metadata tombstones preserve UUID immutability after
collection.

## Private protocol

Every HTTP request and WebSocket handshake requires `Authorization: Bearer SECRET`.
The supervisor uses constant-time credential comparison. A trusted API supplies the
consumer identity; resources belonging to another consumer return 404. UUIDs are
opaque resource IDs. Wire schemas reject extra object fields and invalid bounds.

| Operation | Request |
| --- | --- |
| Upload artifact | `PUT /v1/artifacts/{uuid}?consumer_id=...`, raw ZIP body, `X-Content-SHA256` header |
| Retire artifact | `DELETE /v1/artifacts/{uuid}?consumer_id=...` |
| Resolve profile | `POST /v1/profiles/resolve`, `{profile_id, command, env}` |
| Resolve job profile | `POST /v1/profiles/resolve-job`, `{profile_id, command}`. Returns profile metadata and the effective lifetime policy. |
| Terminal | `WS /v1/sandboxes/{uuid}/terminal?consumer_id=...` |
| Readiness | `GET /readyz`, supervisor identity and dependency results |

### Admission and capacity

The internal accepted `spec` records the resolved profile, command, environment
and policy alongside the artifact ID. Interactive clients supply the artifact
ID. Job clients also select an operator-approved profile and argument vector.
A repeated consumer/idempotency key returns the same ID only for the exact
canonical specification; changed requests return 409. Capacity is eight sandboxes
by default, including uncertain creation and pending deletion. The
[consumer API](consumer-api.md#request-sequence) describes the returned status.

### Prevent execution after a stop

Before creating a journal record, the ensure operation rechecks the immutable
admission stored in SQL. A stopped admission can only initialize cleanup. A
cleaned, missing, or mismatched admission cannot recreate execution.

The final Docker start and a committed stop request use the same SQL row lock.
That prevents startup from racing past a stop. Capacity is released only when
container absence has been confirmed for the current execution generation.

### Terminal relay

The private terminal uses the same output sequences and JSON controls as the
[consumer terminal](consumer-api.md#connect-a-terminal). Handshake denials return
bounded HTTP JSON responses:

| Status | Supervisor denial |
| --- | --- |
| 401 | Invalid supervisor credentials |
| 404 | Resource ownership is unavailable |
| 409 | The lifecycle state does not allow attachment |
| 503 | A replacement supervisor has not taken the terminal over yet |

The API authenticates consumers before contacting the supervisor. It maps an
internal authentication failure or an unsupported denial code to 503.

Only a browser-origin attach after downstream WebSocket acceptance acquires an
epoch. Opening the private relay alone does not renew disconnect grace. PID 1
in the container retains output until a supervisor first attaches, so initial
output is preserved even without Docker logs.

## Embedded Temporal execution

Admission atomically reserves a capacity slot, artifact reference and command.
After commit, the API attempts signal-with-start within one second. A crash or
transport failure leaves a pending command; committed acceptance still succeeds.
Status, matching retries and stop requests use SQL during Temporal outages.

The supervisor holds an exclusive OS lock on its data directory before opening
execution resources. SDK workers poll stable installation/host lifecycle and
maintenance queues. Activities invoke the Supervisor directly and validate ownership;
boot/generation fences and SQL's final-start lock remain mandatory.

The lifecycle workflow awaits provisioning, inspects/renews every 30 seconds,
and retries cleanup across worker restarts with a ten-second maximum retry interval
and no overall cleanup timeout. Removal completes only when journaled physical
absence is accepted by SQL with accounting release. Uncertain creation/deletion retains
both capacity and artifact references. Local monotonic deadlines enforce absolute,
idle, disconnect and control-lease limits during dependency outages. Safety retries
cannot release accounting or assume that an unseen pending create was cancelled.

Attachment and termination events make a bounded direct SQL projection and
workflow notification. Failed notifications are repaired by activity inspection.
Input timestamps are journal-flushed on a one-second cadence and can lag in SQL
by one inspection interval; expiry uses current local facts. PTY bytes never enter
SQL observations or Temporal history. Terminal framing/replay remain unchanged.

## Native maintenance

Pending start/stop delivery runs in a supervised loop in the supervisor process.
It starts immediately, attempts up to 32 commands with eight concurrent deliveries
and a 20-second deadline, then waits five seconds before the next pass. Failed
deliveries stay pending and produce warnings; an empty pass creates no Temporal
workflow or log event.

Startup creates or verifies two installation/host-specific Temporal Schedules
before serving. Both run at midnight and noon UTC, skip overlapping runs and
have a 12-hour catch-up window:

| Operation | Interval | Bounds |
| --- | --- | --- |
| Artifact collection | 12 hours | Drain eligible artifacts in batches of 100, then scan orphan files |
| SQL retention | 12 hours | Compact eligible journal records, then purge eligible SQL rows in batches of 1,000 |

Each activity attempt has a 20-second deadline and a 60-second overall retry
deadline. Maintenance activity capacity is separate from lifecycle capacity;
one failed operation does not suppress the other schedule or lease renewal.

Startup upgrades the shipped 30-second and five-minute cleanup schedules and
deletes the retired command and journal schedules at their known old intervals
(5 or 15 seconds for commands, 30 or 60 seconds for journals). Other schedule
changes, including pauses, are rejected. Handlers remain available for maintenance
workflows that already started. Missing, paused or incompatible cleanup schedules
close new admission.

New admission also rejects an oldest pending command over 30 seconds or a backlog
of 100. Readiness verifies SQL, supervisor health, schedule configuration and
recent lifecycle pollers. Poller presence is evidence up to 90 seconds old, not
instantaneous worker liveness.

## Ownership and retention

Before a lifecycle workflow finishes, its facts activity compacts the local journal
record once SQL confirms cleanup. If the record still has unsettled work, the
activity retries with `CleanupPending`. One startup compaction pass and the
twice-daily retention schedule also reclaim eligible records from older completed
workflows.

Only executions whose removal is saved in the journal, without pending create
operations, uncertainty, active activities or terminal sessions, can be compacted.
SQL must confirm the immutable request and terminal accounting release; unavailable SQL never permits
forgetting. Normal admission stops at 128 retained journal records, with eight
additional cleanup-only identities. Journal failures close new admission until a
full save succeeds. An uncertain create plus lost journal writes may
still require operator investigation.

Worker execution shares the supervisor process and its Docker trust boundary.
Jobs and open terminals outlive it. Shutdown closes terminal admission, drains SDK work within
its 25-second grace, and retains uncertain physical operations for restart cleanup.

## Verification

Time-skipping workflow tests use the checksum-pinned executable for your platform in
[test-server-pins.json](../tests/test-server-pins.json), supplied as
`BOXIE_TEST_SERVER`. Production tests use the pinned self-hosted Temporal image,
mTLS and real PostgreSQL. Run the isolated native lifecycle harness using:

```sh
uv run python packages/boxie/tests/run_integration.py --runtime runsc
```

The [native lifecycle workflow](../../../.github/workflows/boxie-lifecycle.yml)
provides Linux amd64/gVisor fault evidence. Local Docker/runc or time-skipping tests
do not establish that gate or production activation readiness. Measure schedule
volume and recovery latency without assuming a performance improvement.
