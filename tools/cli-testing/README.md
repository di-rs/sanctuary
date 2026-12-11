# cli-testing

`cli-testing` connects CLI test recipes, fixture expectations, and independent
reference output. One package provides the installed command and the Rust test
library; its nested `macros/` crate implements the re-exported `#[test_case]`
attribute. Cargo requires procedural macros to use a separate crate.

Use the [Rust authoring guide](docs/testing.md) for TOML cases, injected contexts,
and manual Rust tests. This page covers inspecting and regenerating fixtures.
Ordinary Cargo and nextest tests only read committed expectations; generation
and promotion are explicit CLI operations.

## Check setup

From the repository root with the pinned Rust toolchain, run the setup check.

<!-- cli-example -->

```sh
cargo run -q -p cli-testing -- doctor
```

`doctor` reports the tool version, its offline mode, and how to select a suite.

## Install the command

From the repository root with the pinned Rust toolchain:

```sh
make install-cli-testing
export PATH="$HOME/.local/bin:$PATH"
cli-testing --help
cli-testing --json doctor
```

The target installs a release binary into `~/.local/bin`; use `PREFIX=/path` to
choose another prefix. With the development launcher installed, `sdev test`
forwards the same arguments to this checkout’s binary. You can also use
`cargo run --locked -p cli-testing --` directly.
The command works outside this checkout when supplied an absolute suite path.
A [companion skill](skill/SKILL.md) describes the installed command workflow.

This is an offline tool. No authentication, network endpoint, user config, or
`init` command is needed. `doctor` without a suite checks the installed tool and
reports how to select fixtures. With `--suite PATH`, it loads and validates the
catalog and reports reference file availability and platform compatibility without
executing references. A successfully inspected setup exits zero even when a
reference is unavailable on this host; normal fixture tests remain usable.

## Find and inspect cases

```sh
cli-testing --json discover --root . --limit 10
cli-testing --suite buildins/cut/tests/cases.toml list
cli-testing --json --suite buildins/cut/tests/cases.toml resolve schema_export
cli-testing --suite buildins/cut/tests/cases.toml explain schema_export
cli-testing --suite buildins/cut/tests/cases.toml validate
```

`discover` recursively finds `tests/cases.toml` under `--root` (default: current
directory), skipping symlinks, hidden directories, `target`, and `node_modules`.
Results are ordered by path. `list` returns recipes in catalog order. Both default
to 50 entries, accept `--limit 1..1000` and `--offset N`, and return `next_offset`
in JSON. Continue with that offset until it is null. Discovery validates each
returned catalog; malformed catalogs fail the command.

A case's exact name is its stable ID within its suite. `resolve NAME` returns that
ID, the canonical suite path, and the execution owner. `explain NAME` shows the
invocation, cwd, inputs, stdin transport, environment overrides, expected streams
and exit status, reference, and declared differences. `validate` also rejects
expected files with no catalog owner, including Rust-owned recipes; it does not
infer ownership by parsing Rust source.

Use `catalog` as the read-only escape hatch: it exports the complete validated
catalog as TOML, or its resolved model with `--json`. The resolved model includes inherited references, expanded fixture paths, and default
expectations; use the original TOML for editing. It does not run commands:

```sh
cli-testing --json --suite buildins/cut/tests/cases.toml catalog
```

`--suite PATH` is required for every command except `doctor` and `discover`. It
must identify the owning package's `tests/cases.toml`. `--suite` and `--json` can
appear before or after the subcommand. Paths are resolved from the invoking cwd;
candidate/reference recipes run in their owning package. The tool has no stdin
protocol; child stdin comes from the catalog.

## Compare a built candidate

From the repository root, build `echo` and compare it with the platform's own
executable. The [echo catalog](../../buildins/echo/tests/cases.toml) declares
`/bin/echo` on macOS and `/usr/bin/echo` on Linux. With the fixture tool installed,
run the following commands.

```sh
cargo build --locked -p echo
cli-testing --json --suite buildins/echo/tests/cases.toml compare \
  --candidate target/debug/echo --host-references --require-match
```

A successful run exits zero. Under `data.selection` in the JSON result,
`selected` counts automatic cases with a reference for this OS, `matched` counts
those that agreed, and `skipped` counts the other cases in the suite. A missing
reference executable or a difference fails the check. `--require-match` also
fails if no case selects this OS. Omit `--json` for a line per case.

To inspect a single case, pass `--case NAME` in place of `--host-references
--require-match`. `compare` checks the candidate's committed expectations and
the reference's declared status and stderr, then compares stdout with any
expected-side adaptation. Manual cases, including generated help and schema
checks, use the candidate's declared contract. Rust-owned cases run through
Cargo or nextest. The fixture tool requires an explicit candidate path.

## Record, review, and apply

Only run trusted repository recipes: references execute with your permissions in
the package directory. They are not sandboxed. Read the package README and use the
specified upstream implementation and locale.

Choose a new output directory outside the package's `tests/` directory:

```sh
cli-testing --suite path/to/tests/cases.toml record --output /tmp/cut-recording
```

The recording examples require a suite with explicit reference recipes; replace
`path/to/tests/cases.toml` with that suite. Interface-only catalogs have nothing
to record. Recording includes reference recipes owned by both TOML and Rust. Manual origins
are skipped. It writes raw `CASE.stdout` and `CASE.stderr` files, then a completed
`recording.json` containing the executable's canonical path and SHA-256, OS release,
optional version output, arguments, effective configured environment, exit status,
input/expectation hashes, and catalog hash. Relevant environment must be declared
in the catalog; unrelated inherited host variables are not copied into the manifest.

Reference exit status and stderr are checked before a capture is accepted.
Shared fixtures must receive identical bytes from every owner. Inline expectations
must already agree and are never rewritten. A failure leaves incomplete staging
for inspection and does not update expectations or create a completed manifest.
Retry into a new directory after fixing the cause.

Review `recording.json` and compare each raw stream with its declared fixture,
including binary differences. Staging preserves raw bytes, including incomplete UTF-8. Once the changes have been reviewed, explicitly promote them:

```sh
cli-testing --suite path/to/tests/cases.toml apply /tmp/cut-recording --dry-run
cli-testing --suite path/to/tests/cases.toml apply /tmp/cut-recording
cargo nextest run -p cut --profile ci
```

`apply --dry-run` performs the same validation and lists files whose bytes would
change without writing expected files. It may execute configured reference version
probes. A preview does not authorize or reserve a later apply; apply revalidates.

`apply` preflights the complete reference case set, catalog, inputs, original
expectations, executable/OS identity, artifact hashes, allowed paths, and shared
fixture conflicts. It writes only catalog-declared expected files. Missing or
edited artifacts and changes since recording require a fresh capture. A changed
expected fixture also makes the old recording stale after promotion. Files whose
bytes already match are left alone. A filesystem error during promotion reports
which files were already written; promotion is not a transaction across files.
Keep staged directories available until review and test verification finish.

For a new fixture, create its declared expected file before loading the catalog;
all referenced fixtures must exist. Populate it with an independently derived
expectation or use an empty placeholder while recording, then review the staged
reference bytes before applying. Ordinary tests will fail while a placeholder
does not match the contract.

## JSON and exit contract

Human mode prints results to stdout and failure diagnostics to stderr. `--json`
prints exactly one schema-versioned envelope to stdout, including errors, with no
human diagnostics mixed into stderr. It is a CLI envelope, not an API response:

```json
{"schema":1,"ok":true,"data":{"suite":"/repo/buildins/cut/tests/cases.toml","id":"tsv_b8","execution":"toml"},"error":null}
```

Failure example:

```json
{"schema":1,"ok":false,"data":null,"error":{"code":"operation_failed","message":"validate failed; rerun without --json for diagnostics"}}
```

Exit codes are 0 for success (including empty pages), 1 for operation/comparison
failure, and 2 for argument parsing failures. Missing `--suite` on an operation
is an operation failure. Help/version exit 0; with `--json` their text is in
`data.text`. JSON error codes are `invalid_arguments`, `operation_failed`, and
`comparison_failed`. Errors omit raw parser input and child diagnostics, which can
contain sensitive values. Explicit catalog reads return configured fixture values;
do not store credentials in test catalogs. The tool has no authentication secrets
to read or print.

The following are representative `data` shapes; paths and counts depend on the
selected suite. Additive fields may appear within schema 1.

| Command family | Example data |
| --- | --- |
| `doctor` | `{"version":"0.1.0","mode":"offline","auth":"not_required","suite":null,"fixtures_found":false,"references":[],"next_step":"discover --root DIR, then pass --suite PATH"}` |
| `discover` | `{"root":"/repo","suites":[{"suite":"/repo/buildins/cut/tests/cases.toml","binary":"cut","cases":25}],"total":4,"next_offset":1}` |
| `list` | `{"suite":"/repo/buildins/cut/tests/cases.toml","cases":[{"name":"tsv_b8","execution":"toml"}],"total":25,"next_offset":1}` (case objects include the full recipe) |
| `resolve` / `explain` | `resolve` returns the example envelope above; `explain` adds `binary`, `cwd`, `env`, `references`, and the full `case` object. |
| `validate` | `{"suite":"/repo/buildins/cut/tests/cases.toml","cases":25,"unreferenced_expected":[]}` |
| `catalog` | `{"suite":"/repo/buildins/cut/tests/cases.toml","catalog":{"schema":1,"binary":"cut","cases":[]}}` (the catalog contains all recipes and references) |
| `compare` | `{"suite":"/repo/buildins/cut/tests/cases.toml","candidate":"/repo/target/debug/cut","cases":[{"id":"tsv_b8","status":"matched"}]}` |
| `record` | `{"suite":"/repo/buildins/cut/tests/cases.toml","directory":"/tmp/cut-recording","manifest":"/tmp/cut-recording/recording.json","cases":24}` |
| `apply` | `{"suite":"/repo/buildins/cut/tests/cases.toml","directory":"/tmp/cut-recording","dry_run":true,"changed_files":["expected/tsv_b8.out"]}` |

Comparison statuses are `matched`, `manual_matched`, `native_required`, and
`failed`. On comparison failure, `data.cases` retains per-case statuses alongside
the error envelope; candidate stdout/stderr are not copied into JSON diagnostics.

## Verify changes

```sh
cargo nextest run -p cli-testing -p cli-testing-macros --profile ci
cargo clippy -p cli-testing -p cli-testing-macros --all-targets
uv run cli-check -p cli-testing
```

Tests exercise macro lifecycle, raw-byte capture, reference failures, stale and
conflicting recordings, dry-run promotion, JSON errors, discovery, and use outside
the repository. Three ignored native tests are failure probes executed by another
test. Shared-library changes also require testing the affected consumers.

[All commands](../../README.md)
