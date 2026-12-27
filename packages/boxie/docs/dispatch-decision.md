# Boxie dispatch ownership

The supervisor takes accepted work straight from PostgreSQL. The API commits a request
and its outbox row in one transaction and does nothing more to deliver it. No workflow
engine or message broker takes part.

```mermaid
flowchart LR
    Consumer --> API[Boxie API process]
    API -->|acceptance, stop intent, status| SQL[(PostgreSQL and outbox)]
    API -->|private control, readiness and relay| Sup[Boxie supervisor process]
    SQL -.->|notification on commit| Sup
    Sup -->|scan, acknowledgement and observations| SQL
    Sup --> Docker[Docker and local journal]
```

## Why not Temporal

Until December 2026 Temporal carried each command from the outbox to workers inside the
supervisor and stored a workflow per sandbox. PostgreSQL already held the same facts:
what was accepted, whether a stop was requested, which supervisor owns the sandbox, and
whether its cleanup is confirmed. Every workflow step read them again before acting. A
second durable store added a server, two databases, certificates and version upgrades
without deciding anything on its own.

Temporal would earn its place again if one request had to run steps on several hosts, or
if a job had steps of its own to retry. Neither exists today.

## How dispatch works

- The transaction that inserts an outbox row also sends a PostgreSQL notification. The
  supervisor holds one connection that listens for it.
- The supervisor also scans every five seconds, so a lost notification or a broken
  listening connection only delays work.
- A scan acknowledges pending commands and starts a task for every sandbox that still
  holds a capacity slot. A replacement supervisor finds unfinished work the same way,
  including work whose command an earlier supervisor acknowledged.
- That task provisions the sandbox, renews its lease every 30 seconds, applies a stop or
  deadline, and repeats cleanup until PostgreSQL records that the container is gone.

On one Linux host with gVisor, the median time from commit to acknowledgement for 20
starts was 10 ms. [Dispatcher](../src/boxie/dispatch/dispatcher.py) ·
[Regressions](../tests/test_dispatch.py)

## Failure and recovery behavior

| Situation | Consumer and operator behavior |
| --- | --- |
| API stops after the commit | The supervisor still sees the command. A matching submission recovers the original ID. |
| Supervisor unavailable or restarting | New admission fails readiness. Status, matching retries and stops still work through PostgreSQL. Running jobs and open terminals continue, and the replacement supervisor takes them over. |
| PostgreSQL unavailable | Requests that need it return 503. The supervisor keeps enforcing local deadlines and retries every step until the database returns. |
| Lost notification or acknowledgement | The next scan finds the command. Reading it again carries no new authority, because each step checks the current SQL state. |
| Stop races with start or cleanup | SQL records the stop durably, and the start guard checks it under lock. Uncertain creation or deletion retains capacity and artifact references until the supervisor proves physical absence. Starting a job still requires its one-time authorization. |

New admission needs a ready supervisor, which includes a completed scan in the last 30
seconds, and fewer than 100 pending commands with none older than 30 seconds.
[Execution and recovery](execution.md#dispatch-and-lifecycle)
