# cli-check

`cli-check` checks the workspace's CLI package layout, tests, documentation, and
benchmark declarations. By default it inspects workspace metadata and files.
Use `cli-check verify echo` to run those checks followed by formatting, Clippy
and native tests for one CLI.

## Check a package

Run from the repository root after `uv sync --all-packages`:

```sh
uv run cli-check -p echo
```

Repeat `-p` for more packages, or omit it to inspect the workspace. Success prints
`CLI checks passed`. Failures go to stderr with a path and rule identifier.
Exit codes are 0 for success, 1 for violations or invalid repository data, and 2
for invalid arguments.

## Select a check

| Command after `uv run` | What it checks |
| --- | --- |
| `cli-check layout -p echo` | One matching package, directory, and binary, using `src/main.rs` |
| `cli-check tests -p echo` | CLI integration test registration, helper dependency, and fixture layout |
| `cli-check docs -p echo` | Package README and the workspace command index |
| `cli-check benches -p echo` | Benchmark suite or explicit exemption |
| `cli-check verify echo` | Run package policy and the native toolchain checks |
| `cli-check boxie echo` | Run the CLI's own tests as [Boxie jobs](#run-tests-in-boxie) |
| `cli-check check-pr --body-file pr.md` | Verify recording evidence for direct CLI changes against the merge base |

Run `uv run --locked sdev index` to refresh the root README when a Cargo binary
is added, moved, renamed or removed, or its listed purpose changes. The
standalone command is `cli-check index`. It rewrites the marked command table
and reports whether it updated the file. The `docs` check compares the table
with the whole workspace, including when you check one package.

| Argument or option | Meaning |
| --- | --- |
| `layout`, `tests`, `docs`, or `benches` | Optional check group; omit it to run all four. |
| `-p, --package NAME` | Select a Cargo package; repeat for more packages. Default: whole workspace. |
| `--root PATH` | Select another Cargo workspace. |
| `--json` | Emit structured results and errors on stdout. |
| `--list-packages` | Discover packages without running checks. |
| `--version` | Show version. |
| `-h, --help` | Print help. |

See the [check reference](docs/checks.md) for inventory limits and benchmark
exemptions. Markdown fragment validation belongs to the separate link checker.

## Run tests in Boxie

`sdev check-boxie` runs a command's own Rust tests as jobs in a local Boxie, one
sandbox for each command. CI does this for every pull request that changes a
command. You need x86-64 Linux with the same or an older glibc than Ubuntu 24.04.
Test programs contain absolute paths, so mount the checkout where sandboxes see
their input:

```sh
sudo mkdir -p /opt/artifact
sudo mount --bind . /opt/artifact
uv run --locked sdev boxie up
uv run --locked sdev check-boxie head sort
```

Pass `--base origin/master` in place of names to test the commands affected by
your branch. Add `--list-packages` to print them without running anything.

Sandboxes have no network, no Python and a workspace that cannot run programs, so
a few tests cannot pass there. [boxie-skips.toml](src/cli_check/boxie-skips.toml)
lists them with the reason. A test that is not listed must pass. A command passes
only when each of its test programs reports a result and at least one test ran.

## Develop the checker

```sh
uv run pytest tools/cli-check/tests
```

Tests exercise the real command in temporary workspaces. The normal commit hook
selects affected packages; run `cli-check` directly during development rather
than invoking the hook runner. Python CI checks the full workspace.

## Architecture

[Workspace discovery](src/cli_check/workspace.py) reads Cargo package metadata.
The [command](src/cli_check/command.py) selects packages and dispatches to independent
layout, test, documentation, and benchmark checks. Checks return diagnostics rather
than modifying packages. [Affected-package selection](src/cli_check/affected.py)
and [hook planning](src/cli_check/hooks.py) keep repository integration separate
from the rules themselves.

## Installed use and JSON

From the repository root, run `uv tool install ./tools/cli-check` to install
`cli-check` on its own, or `make install-python` to install all four standalone
Python tools. Add `~/.local/bin` to `PATH`. Installation requires uv and Python
3.15+. Checking requires Cargo.

```sh
cli-check --json --root /path/to/workspace --list-packages
cli-check --json --root /path/to/workspace tests -p echo
cli-check --json --root /path/to/workspace
```

Without `--root`, discovery starts at the current directory. JSON is a CLI
envelope: discovery returns `{"ok":true,"data":{"packages":[...]}}`, with each
package containing `name`, absolute `path`, and boolean `cli`. Check results use
`{"ok":true,"data":{"root":"...","packages":["echo"],"checks":["tests"],"diagnostics":[]}}`.
Violations set `ok: false`, exit 1, and populate diagnostics with stable `path`,
`group`, `rule`, and `message` fields in sorted order.

Operational errors return `{"ok":false,"error":{"kind":"operation","message":"..."}}`;
argument errors use kind `arguments` and exit 2. All JSON goes to stdout;
stderr stays available for diagnostics. Help/version remain text. Text mode
retains the existing success and diagnostic formatting.

## Run CLI catalogs in a local ARM64 Linux VM

On an Apple Silicon Mac, `make verify-linux-vm` builds the workspace's release
commands for `aarch64-unknown-linux-gnu` and runs their automatic fixture
cases under Linux. The guest boots Docker Desktop's installed kernel and a
read-only copy of its factory filesystem. It runs without a Docker daemon,
network interface, or host directory mount. Each command runs as UID 65532.
The verifier packs the built commands and fixtures into a tar archive on a second
read-only disk. The guest extracts it into memory and remounts the fixtures
read-only before starting the tests.

Install QEMU, libarchive (`bsdtar`), GNU coreutils (`gtimeout`), the Rust target,
and a matching ARM64 GNU/Linux linker and C compiler for Cargo and native dependencies. Cargo uses
the workspace toolchain, target configuration, cache and lockfile. Run this from
the repository root after configuring the cross compiler:

```sh
rustup target add aarch64-unknown-linux-gnu
make verify-linux-vm
```

Set `LINUX_VM_TARGET=aarch64-unknown-linux-musl` to test a statically linked
release with a musl toolchain. The default GNU target matches the reference
userland when libc exposes different limits such as `getconf ARG_MAX`.

The final `SANCTUARY_VM_PASS` line confirms that every discovered catalog and the GNU smoke checks passed.
The smoke checks compare bytes, statuses, links and file effects against
the guest’s installed coreutils, grep and findutils. For `cp` and `mv`, two
sources share a destination name and a third follows the collision. The check
compares the final source and destination trees, their file contents and their
permission bits with the GNU results.
Set `LINUX_VM_REFERENCES=1` to also compare against the guest's installed
reference programs. A missing executable or a byte difference fails that check.
Use `LINUX_VM_KERNEL` and `LINUX_VM_ROOTFS` to select another compatible ARM64
kernel and EROFS image with util-linux, a shell and SysRq power-off enabled.
`LINUX_VM_TIMEOUT` defaults to 300 seconds. The guest uses temporary storage.

This target covers automatic catalog cases. Native Rust integration tests,
Boxie session lifecycle checks and production container builds have their own
verification paths. Timings under CPU emulation are unsuitable for benchmark claims.
