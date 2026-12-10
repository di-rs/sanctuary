# CLI playground architecture

CLI playground is an internal consumer of Sanctuary. Today it uses Boxie's private
HTTP/WebSocket API to turn a pull request's binaries into browser terminals. It owns
preview selection and browser sessions; Boxie owns sandbox execution and isolation.
The [platform direction](../../../docs/platform-direction.md) describes the intended
consumer boundary as Sanctuary develops.

## From pull request to terminal

Untrusted PR jobs compile binaries. A separate trusted publisher uploads them and
updates the preview link. Opening that link loads the Svelte frontend and requests
a session through the Python/FastAPI gateway. Publication does not itself start a
sandbox. The gateway uses its server-side consumer credential to ask Boxie for one.

Native containers preserve the repository commands' filesystem, process, and
interactive-terminal behavior. Browser-only execution would require a different
compatibility target. The frontend renders the terminal; it does not execute the
uploaded binaries or parse shell commands.

```mermaid
flowchart LR
    Build[PR build] --> Publisher[Trusted publisher]
    Publisher --> Gateway[Playground gateway]
    Browser[Svelte and xterm browser] <--> Gateway
    Gateway --> DB[(Preview and session database)]
    Gateway --> Staging[Pending upload ZIPs]
    Gateway <--> Boxie[Private Boxie API]
```

The gateway stores metadata in its own PostgreSQL database and stages unfinished
uploads on disk. [Database and recovery](database.md) explains transactions and
reconciliation. The Boxie client uses consumer contracts without importing the
Boxie runtime. It cannot choose privileged execution settings or access Docker.

Browser reconnect behavior and terminal limits are documented in the
[README](../README.md#terminal-recovery). [Preview publication](previews.md) covers
trusted publication and credentials; [deployment](deployment.md) covers service
composition, and [observability](observability.md) covers request tracing.

## Command explorer and terminal ownership

The explorer consumes the revision catalog described in [preview publication](previews.md#build-and-comparison-contract).
Clap reflection supplies the command tree during the unprivileged build. Trusted
publication validates data and digests without invoking the executable; the gateway
persists that reference separately from Boxie's executable artifact.

The preview pins the first runnable revision to the workspace. TanStack Query
polls the latest build status and caches each command catalog by preview and
revision. Typing a command or opening the mobile drawer updates the explorer
while the same xterm instance stays mounted. Reconnecting resumes that session.
Resetting or switching builds disposes the old terminal, reads fresh metadata,
and opens a workspace for the current runnable revision.

The command builder uses the Svelte implementation of the AI Elements suggestion
pattern. Its Tailwind buttons insert command and flag suggestions into the editable
shell line. A code block renders the selected command's usage from the same
catalog. Both components live in the frontend so the playground can share
focus styles and respect its existing session state.
[Suggestion pattern](https://shadcn-svelte.com/docs/ai-elements/suggestion) ·
[Component source](https://github.com/huntabyte/shadcn-svelte/tree/7da90a37d6d55912dac175b6eac988e6830f0136/docs/src/lib/registry/ui) ·
[License](../frontend/public/shadcn-svelte.LICENSE.txt)

The explorer renders metadata as text. Insertion shell-quotes individual command
and flag tokens, rejects terminal control characters, and passes the text through
the terminal's existing paste path. It never sends Enter or operand placeholders.
Command details and comparison badges have no effect on terminal ownership.

## Domain, application and adapters

The synchronous [domain](../src/cli_playground/domain.py) decides whether a build
can publish and how session attachment claims change. It accepts validated values
and an explicit time, and performs no database, filesystem or network operations.
[Sandbox contracts](../src/cli_playground/sandbox.py) likewise have no transport
implementation.

The [persistence ports](../src/cli_playground/ports.py) expose async methods
returning domain values. The async [application service](../src/cli_playground/service.py)
calls them directly, for example `await self.store.get(preview_id)`. Domain code
does not receive SQL sessions or await database calls.

The PostgreSQL adapters in [storage.py](../src/cli_playground/storage.py) and
[session_store.py](../src/cli_playground/session_store.py) receive a shared async
session factory from [database.py](../src/cli_playground/database.py). Each database
operation opens and closes its own `AsyncSession` through the async `connection`
context manager. Writes use short transactions. SQL queries use the async psycopg
driver, so waiting for the database yields to the event loop. HTTP/WebSocket and
Boxie transport remain asynchronous.
