# Boxie architecture

Boxie is Sanctuary's sandbox runtime. It separates request acceptance from physical
execution so API retries and process failures do not lose track of owned resources.
The [consumer API](consumer-api.md) is its integration boundary; the playground is
one caller, not a runtime dependency.

## Request and execution ownership

The API authenticates consumers and commits admission, ownership, and capacity to
PostgreSQL. The supervisor takes committed work from there
([dispatch decision](dispatch-decision.md)) and alone owns Docker access, artifact files,
and PTY connections. Its local journal records execution intent before container creation.

```mermaid
flowchart LR
    Consumer --> API[Boxie API]
    API --> SQL[(PostgreSQL and outbox)]
    API <--> Supervisor
    Supervisor <-->|commands and observations| SQL
    Supervisor --> Files[Artifacts and journal]
    Supervisor --> Docker[Docker with gVisor]
```

SQL records accepted ownership and accounting; the supervisor reconciles those
records with physical resources. Uncertain creation or deletion keeps capacity
and artifact references reserved. Local deadlines keep enforcing safety during
dependency outages. See [the admission boundary decision](admission.md) for
transaction ownership and [execution and recovery](execution.md) for the
lifecycle contract, limits, and maintenance behavior.

## Durability boundary

A noninteractive job runs in its own container and writes its output to that
container's Docker log, so it does not depend on a connection to the supervisor.
A replacement supervisor finds the job through the journal and SQL, reads the log
from the start and records the result. Boxie never starts the command a second
time. See [job recovery](execution.md#noninteractive-job-recovery) for each case.

A terminal's PTY also lives in its container, held by a small program that keeps
recent output. A replacement supervisor attaches to that program and continues
from the same output sequence. See
[terminal recovery](execution.md#terminal-recovery). Terminals and [script jobs](run-a-script.md) both run
Shish, each from its own target in the [sandbox Dockerfile](../sandbox/Dockerfile). The
[durability plan](../../shish/docs/durability.md) covers the remaining work.

The workspace of a [saved box](boxes.md) is a disk image in the supervisor's data
directory, so it does not depend on any container. PostgreSQL records who owns
the box and which sandbox may use it.

Database migrations and retention belong to [database operations](database.md).
[Deployment](deployment.md) covers installation and
[observability](observability.md) covers diagnostics.

## Source organization

The consumer API and supervisor transport share explicit wire contracts under
`boxie/contracts/`; cli-playground keeps its own consumer models and has no Boxie
runtime dependency. `application/ports.py` defines the interfaces consumed by the
API. Routes receive those interfaces directly.

The supervisor implementation is grouped by responsibility:

- `dispatch/`: the outbox scan, one lifecycle task per unfinished sandbox, and
  twice-daily maintenance.
- `sandbox/execution/`: coordination, one execution owner per sandbox, journal,
  provisioning, physical reconciliation and retention.
- `sandbox/terminal/`: in-container PTY protocol, bounded replay and WebSocket session delivery.
- `sandbox/transport/`: authenticated supervisor client/server and terminal relay.
- `backup/`: copies of saved boxes in other storage and their restore, run by the separate
  `boxie-box-backup` process.
- `bootstrap/`: configuration loading, dependency construction, readiness probes
  and background service startup/shutdown.

Each `SandboxExecution` owns its locks, deadlines, tasks, terminal and session
references. Persisted `ExecutionRecord` values retain the journal format.
A terminal session pins its execution until WebSocket delivery and closing finish;
retention requires settled local work, a saved removal confirmation and the
control-plane receipt before removing the record and execution together.

Network adapters validate incoming terminal controls once and return typed events
to relays, which serialize them for the next connection.
