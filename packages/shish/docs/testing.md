# Verify shish behavior

Run package-owned checks from the repository root:

```sh
cargo fmt -p shish -p true -p false --check
cargo clippy -p shish -p true -p false --all-targets
cargo nextest run -p shish -p true -p false --profile ci
cargo test -p true -p false --doc
uv run cli-check -p shish -p true -p false
```

The [utility tests](../tests/builtins.rs) read package names from the checkout
independently of the [dispatch table](../src/commands.rs). Each registered
parser must identify the matching command. The tests also exercise precedence,
temporary assignments, directory changes, pipes larger than the pipe buffer,
early reader exit, binary input and diagnostics. Run them with
`cargo test --locked -p shish --test builtins`.

Normal tests assert exact status and both output streams; filesystem cases use
isolated temporary directories. Diagnostics containing temporary absolute paths
use narrowly scoped predicates. [The shared command helper](../tests/support/mod.rs)
clears inherited environment and sets locale, PATH, HOME, and cwd explicitly.
Older foundation tests use repository defaults with case-specific overrides.

The [PTY driver](../tests/support/pty.rs) starts the built CLI in an isolated
terminal and temporary home, renders terminal escape sequences with vt100, and
answers cursor-position queries. Each expected observation and exit has a
six-second deadline; terminal output is capped at 1 MiB. PTY output is necessarily
one combined stream; stream separation is asserted in noninteractive tests.
The driver tracks only its shell's descendants, checks process start identity,
kills surviving descendants on drop, and reaps its shell. A regression verifies
cleanup while a child is still running. Tests do not inspect unrelated process
arguments or write to the user's history. Use short-lived jobs and explicit waits
in addition to the cleanup guard.

The initial PTY audit verifies input/EOF and foreground Ctrl-C/status 130. It does
not prove every completion, history, job-control, or terminal-resize behavior.
Each feature has its own focused case. Assertions should distinguish
executed output from echoed input and should inspect the rendered screen when
cursor movement matters. Wait for `expect_line("shish-test> ")` between commands;
a substring match can see an old prompt, and the input backend can discard input
queued beyond the command it has just returned.

## Known-failing acceptance cases

Ten ignored cases capture the remaining [known gaps](compatibility-gaps.md).
Four cover POSIX behavior (P02–P04 and P06), five cover interactive behavior
(C28, C34, C44, J54 and H68), and one covers the multiline stdin time budget.
Run these cases from the repository root.

```sh
cargo nextest run -p shish --profile ci --run-ignored only
```

A passing default suite does not establish conformance: it excludes these
known-failing cases.

## Independent expectations

The [compatibility reference](compatibility.md#reading-the-evidence) records the
audit environments and reference shell. Omit `--posix` for Bash-extension checks.
Record executable/version/mode when adding another reference.
Specification-derived expectations take precedence over reference behavior where
the reference predates POSIX.1-2024. No snapshot generator uses shish as its oracle.

Repository CI runs workspace tests; local work runs affected packages only. The
PTY test helpers use portable-pty, sysinfo, and vt100. Dependency requirements live
in [Cargo.toml](../Cargo.toml); [Cargo.lock](../../../Cargo.lock) records resolved
versions. Use the lockfile from the revision under test when reproducing a run.
