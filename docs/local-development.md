# Local development

Run the playground, PostgreSQL, all workspace CLIs, and real Bash terminal sessions
with `sdev local`, which runs the standalone `local-dev` tool. Each worktree gets its own Compose project and
Docker-assigned loopback port, so several checkouts can run concurrently.

## Verify Linux commands locally

Run `make verify-linux` from the repository root with a local Docker engine and
BuildKit. The first run downloads the pinned Debian Rust image, the toolchain in
`rust-toolchain.toml`, and the locked Cargo dependencies. Docker builds every
workspace binary and runs the Rust workspace tests and doctests as an unprivileged
user. For each builtin catalog, `cli-testing` compares the built command with
the catalog’s Linux references. The build log reports matched, selected and
skipped case counts per command and in total. Skipped cases include manual
expectations, native Rust scenarios and comparisons for another OS. A missing
Linux reference, a failed comparison or a run with zero matches fails the build.

A separate smoke test checks GNU commands in a pipeline and compares filesystem
effects such as hard-link identity and the permissions on newly created files.
It also checks exit statuses, including grep’s status 1 when no line matches.

Docker uses its native Linux architecture unless you set `DOCKER_DEFAULT_PLATFORM`
or `LINUX_PLATFORM`. On Apple Silicon, run
`make verify-linux LINUX_PLATFORM=linux/amd64` to check the architecture Boxie
accepts for published CLI executables. The second architecture gets a separate
Rust build cache.

## Verify the Boxie runtime

Run `make verify-boxie` on a disposable Linux x86-64 machine with a local Docker
Engine, Compose, gVisor registered as `runsc`, rustup, uv, pnpm, Node and the
Chromium system libraries. The target builds the sandbox, Boxie, playground,
and release echo executable from the checkout. It runs the native lifecycle and
browser scenarios with PostgreSQL, Temporal, and the sandbox supervisor.

On macOS, `BOXIE_VM=sanctuary-test make verify-boxie` copies the current
working tree, including untracked files outside Git's ignore rules, into a
temporary directory in the named local Lima guest. Configure the guest with the
Linux prerequisites above. The test removes its temporary source copy on exit.
Use a guest containing disposable development resources and run one Boxie check
at a time, since the integration fixtures share local image tags.

## Start the stack

Install uv (version required by the root pyproject), and start a local Docker
engine with the Compose plugin and BuildKit. uv supplies the repository's Python
version and dependencies. Rust and frontend builds run inside Docker; the first
build needs network access and can take several minutes. Apple Silicon uses
Linux amd64 emulation to preserve the artifact validator's executable format.

From the checkout root:

```sh
uv run --locked sdev local up
```

The launcher prints every Compose command, streams build progress, waits for
healthy services, and prints `Ready: http://127.0.0.1:<assigned-port>/`. Open that
URL. The root redirects to the local preview with the command explorer and
terminal. Type `biggie --help` or choose a CLI in the sidebar.

Logs continue in the console. Ctrl+C stops following logs and leaves the stack
running. Stop and remove it with `uv run --locked sdev local down`. PostgreSQL uses temporary storage. Recreating its container discards preview data.
Recreating the playground starts fresh sessions. Session files use a private
Docker volume that supports Linux access ACLs, including Kara's atomic saves.
`down` removes that volume and this worktree's disposable data.

## Run scripts on a local Boxie

`uv run --locked sdev boxie up` starts the real Boxie API and supervisor for this
worktree, with its own PostgreSQL and Temporal. Use it to submit scripts and to try
restarts. It runs beside the playground stack above, and each has its own `down`.
[Run a script as a durable job](../packages/boxie/docs/run-a-script.md) covers
submission, recovery and cleanup.

The launcher uses gVisor when Docker has `runsc` registered. Otherwise it prints a
warning and uses Docker's default runtime, which shares the host's kernel.

## Commands

Run these from the checkout root:

| Command | Effect |
| --- | --- |
| `uv run --locked sdev local up` | Build, start, wait for health, then follow logs |
| `uv run --locked sdev local start` | Build and start, then return after readiness |
| `uv run --locked sdev local up --detach` | Same as `start` |
| `uv run --locked sdev local start --no-build` | Start using existing images |
| `uv run --locked sdev local build` | Build images without starting containers |
| `uv run --locked sdev local logs` | Follow the last 100 lines and new logs |
| `uv run --locked sdev local logs --no-follow` | Print recent logs and return |
| `uv run --locked sdev local status` | Show this worktree's services, health, and ports |
| `uv run --locked sdev local url` | Print its currently assigned URL |
| `uv run --locked sdev local down` | Remove this worktree's containers and network |
| `uv run --locked sdev local config` | Inspect resolved Compose configuration; no daemon needed |
| `uv run --locked sdev local doctor` | Check Docker, show its context/version, and validate configuration |
| `uv run --locked sdev local --help` | List commands without requiring Docker |

`up` also accepts `--no-build`. Source files are copied into images; there is no
live reload or host source mount. After edits, run `start` again and reload the
browser using the printed URL. A recreated container may receive a different port.

For local CLI verification and reviewable WebM videos, follow the
[CLI recording guide](cli-development.md#record-a-visible-change).

## Multiple worktrees

Run `uv run --locked sdev local start` in each worktree. Project names contain the checkout
folder name and a hash of its canonical absolute path. Two folders named
`sanctuary` still get different networks, containers, images, and database data.
Repeated commands in one worktree operate on its existing project. Docker chooses
ports atomically when publishing containers; the launcher does not reserve ports
with a separate probe or maintain a state file.

The CLI can find the checkout from a subdirectory. To select another checkout
from elsewhere, use the installed launcher.

```sh
sdev --root /path/to/another/worktree local status
```

Use a local Docker context: the printed loopback URL refers to the Docker host.
Before moving or deleting a worktree, run `down` there; its old absolute path is
part of its project identity. The launcher never removes other projects. Older
stacks named `sanctuary-playground-dev` are separate and are not automatically
stopped by this command.

## What runs

The [Python launcher](../tools/local-dev/src/local_dev/stack.py) executes the
[Compose manifest](../tools/cli-playground/compose.dev.yml) with an explicit
project name and file path. `config` shows the resolved paths and services. There
are no hidden background launchers or host service installs.
The older `tools/dev.sh` entrypoint forwards arguments to this Python CLI.

The playground image builds the frontend and all Rust CLI binaries, generates
command metadata, migrates the development database, and publishes a local preview.
It uses the terminal transport test harness with real Bash PTYs. All sessions in
one worktree share a non-root container. Only the UI's dynamically assigned
loopback port is published; PostgreSQL is private to that Compose network.

This portable setup is for trusted local code and disposable data. It does not
run production Boxie sandbox isolation, gVisor, or Temporal. For those components,
use [`sdev boxie`](#run-scripts-on-a-local-boxie) or the native Linux setup below. Local previews have no merge-base comparison.

## Troubleshooting

| Symptom | Action |
| --- | --- |
| Docker is unreachable | Start the daemon and run `uv run --locked sdev local doctor`; check the active context |
| Unknown Compose option | Update the Compose plugin to support `up --wait` and `--wait-timeout` |
| Build fails | Read the streamed error, fix the source or dependency access, and rerun `start` |
| Health check fails | Startup prints service status and recent logs; use `logs` to investigate, then rerun `start` |
| Browser URL stopped working | Run `url`; container recreation can change the port |
| UI changes are missing | Run `start` to rebuild, wait for readiness, then reload |
| Need a clean environment | Run `down`, then `up`; development data will be discarded |

Failed startup leaves containers available for inspection. The CLI exits nonzero
on errors and returns 130 when interrupted. No arbitrary listener is killed to
make room for the stack.

## Work on a CLI or run checks on the host

Compose is sufficient for trying the UI and commands. For host development, install
Rust through rustup (the version is in [rust-toolchain.toml](../rust-toolchain.toml))
and uv for the Python workspace. Frontend checks additionally need Node and pnpm
matching [package.json](../tools/cli-playground/frontend/package.json).

Examples from the repository root:

```sh
cargo run -p echo -- hello
cargo test -p echo
uv sync --all-packages
pnpm --dir tools/cli-playground/frontend install --frozen-lockfile
pnpm --dir tools/cli-playground/frontend check
pnpm --dir tools/cli-playground/frontend test
pnpm --dir tools/cli-playground/frontend build
```

Run affected packages' checks directly. The playground browser integration suite
uses host port 8765 and a separate PostgreSQL test database. The worktree stack
uses a dynamically assigned port.

```sh
uv run --all-packages pytest -m integration \
  tools/cli-playground/tests/test_browser.py -q
```

Build the frontend before that browser test; it serves the compiled assets.
See the [playground guide](../tools/cli-playground/README.md#develop-the-service)
for terminal-specific testing and [repository instructions](../AGENTS.md) for
package verification requirements.

## Work on Boxie and the full service stack

To run a changed Boxie end to end, use
[`sdev boxie`](#run-scripts-on-a-local-boxie). For production service integration,
credentials and native permissions, use a disposable native Linux host with Docker and the `runsc`
runtime registered. Docker Desktop can build the images but does not validate
these production boundaries.

Start with [Boxie's native Linux setup](../packages/boxie/docs/deployment.md#configure-a-disposable-native-linux-host).
It covers private PostgreSQL and Temporal services, certificates, database
migrations, approved profiles, and separate API/supervisor configuration. Then
connect the [playground to that Boxie service](../tools/cli-playground/README.md#run-against-a-real-boxie-service)
with its own database and consumer credential. Those services use their own
Compose projects; `local-dev down` does not manage them.

This setup is deliberately separate from the portable playground shortcut, which
exercises neither gVisor nor Temporal. Shared-host provisioning and releases remain in the
[infrastructure guide](../infra/README.md).
