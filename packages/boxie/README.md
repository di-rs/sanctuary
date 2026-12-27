# Boxie

Boxie runs shell scripts and terminals in isolated Linux sandboxes. A running
script keeps going when Boxie's supervisor restarts or crashes, and its output,
saved files and exit status are stored for collection by job ID. An open terminal
keeps going too, and its client can reconnect to the same shell. A saved box keeps
its files from one run to the next.

Boxie works through a private API. The browser playground is one consumer, and
Boxie can also run independently.

## Try it

From the repository root, with uv and Docker Compose:

```sh
uv run --locked sdev boxie up
uv run --locked sdev boxie run script.sh
```

[Run a script as a durable job](docs/run-a-script.md) goes on to crash the
supervisor partway through a script and collect the result.

## Use the API

An integration uploads a ZIP, creates a sandbox from that artifact, connects a
terminal, then stops the sandbox when finished. Start with the
[consumer API guide](docs/consumer-api.md) for the request sequence and terminal
protocol. You need a private API URL and consumer credential from the operator.

For batch work, [submit a job](docs/consumer-api.md#submit-a-job-and-retrieve-its-result)
with an approved command and artifact. Save the job ID to retrieve the outcome,
bounded output and saved files later.

Terminals and script jobs run [Shish](../shish/README.md) in Bash mode with
Ubuntu's utilities. Terminals start with sample files. Neither has a network, and
Boxie limits their CPU, memory, disk, and lifetime. Consumers select uploaded files; they cannot
choose arbitrary commands, environment settings, or isolation profiles.

## Run a deployment

Start with the [infrastructure guide](docs/deployment.md). You need PostgreSQL,
private credentials, and a native Linux host with gVisor (`runsc`).
Docker Desktop can build images, but it cannot validate the required isolation.

The [configuration guide](docs/configuration.md) contains supervisor and API
configuration examples and startup commands. Run one supervisor per data directory,
and make artifact storage visible at the same absolute path to the supervisor
and Docker.

## How it works

The API records requests; the supervisor owns physical execution. Read
[architecture](docs/architecture.md) for the component boundaries and
[execution and recovery](docs/execution.md) for lifecycle guarantees.

## Develop Boxie

Run focused tests with `uv run pytest packages/boxie/tests`.
Integration tests require their external dependencies; native isolation checks
run through the [lifecycle workflow](../../.github/workflows/boxie-lifecycle.yml).
Passing local tests does not establish production readiness.

## Documentation

- [Run a script as a durable job](docs/run-a-script.md)
- [Keep files in a saved box](docs/boxes.md)
- [Architecture](docs/architecture.md)
- [Consumer API](docs/consumer-api.md)
- [Configuration](docs/configuration.md)
- [Execution](docs/execution.md)
- [Database](docs/database.md)
- [Observability](docs/observability.md)
- [Deployment](docs/deployment.md)
- [Dispatch decision](docs/dispatch-decision.md)

[All projects](../../README.md)
