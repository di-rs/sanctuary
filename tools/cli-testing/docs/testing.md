# CLI testing in Rust

`cli-testing` connects a CLI invocation, its inputs, expected bytes, and independent
reference recipe in one named test case. Use TOML for straightforward cases,
`#[test_case]` for a case with Rust customization, and ordinary Rust tests for
multiple commands, signals, or custom pipes. These conventions apply to every CLI
in the repository. See [cat](../../../buildins/cat/tests/cases.toml) for piped
input, [cut](../../../buildins/cut/tests/cases.toml) for expected byte
adaptations, and [grep](../../../buildins/grep/tests/cases.toml) for a nonzero
exit status. [Shish](../../../packages/shish/tests/cases.toml) keeps only help
and schema checks in its catalog.

Add `cli-testing.workspace = true` under the consuming package's
`[dev-dependencies]`. Ordinary tests use committed fixtures, never execute the
reference, and never update expectations.

## Test the first README example

Put the first runnable example in the README's first section, in a top-level
`sh` fence preceded by the `<!-- cli-example -->` comment. End the example with
`cargo run -q -p NAME --` and its arguments on one line. When a registry dependency
shares the package name, use `cargo run -q --bin NAME --` or select the manifest
with `cargo run -q --manifest-path buildins/NAME/Cargo.toml --`. You can prepare
inputs with POSIX shell commands before the invocation or pipe a `printf` into it.

In `tests/cli.rs`, register the expected exit status and exact stdout. For
example, the [echo README](../../../buildins/echo/README.md) prints a greeting.

```rust,ignore
cli_testing::readme_example!(0, "hello world\n");
```

The test reads the command from the README and substitutes the built binary
for the Cargo launcher. The macro also checks for empty stderr. The shell runs
in a temporary directory with logging disabled, C locale, and UTC. It sets
`TMPDIR` to that directory. Pass `mktemp` a template such as
`"${TMPDIR:-/tmp}/example.XXXXXX"` to keep files there on Linux and macOS.

For a case that needs fixtures or file assertions, name the native test
`readme_example`. Create a workspace with `cx.workspace()?` and keep it alive
while you run `workspace.readme_cmd()?` and check the results. The
[touch case](../../../buildins/touch/tests/cli.rs) checks the file that its
example creates. Give OS-specific cases a reference or platform condition.
The [Kara case](../../../packages/kara/tests/cli.rs) uses a PTY driven by Python 3
on Linux and macOS to check the saved bytes and the terminal output.

## Register a catalog

Keep the package's native tests in `tests/cli.rs`. Add a separate Cargo target:

```toml
[[test]]
name = "catalog"
path = "tests/catalog.rs"
harness = false
```

Put this runner in `tests/catalog.rs`:

```rust,ignore
fn main() -> std::process::ExitCode {
    cli_testing::run_catalog(&cli_testing::context!())
}
```

Each automatic case becomes an individually discoverable `libtest-mimic` test.
TOML is loaded at runtime; editing a recipe does not require regenerating Rust.
Invalid catalogs produce a failing `catalog_is_valid` test. For example, from
the repository root:

```sh
cargo test -p cut --test catalog -- --list
cargo test -p cut --test catalog schema_export -- --exact
cargo nextest run -p cut --profile ci -E 'test(=schema_export) | test(=help_long)'
```

Both generated checks belong to `catalog`; command-specific native tests stay in `cli`.

## Write a straightforward case

A catalog lives at `tests/cases.toml`. Declare each input filename once. Cases
refer to its stable fixture ID; output filenames default to the case name:

```toml
schema = 1
binary = "cat"
reference = "cat"

[fixtures]
fox = "fox.txt"

[references.cat]
program = "/bin/cat"
platform = "macos"

[[cases]]
name = "fox"
args = [{ fixture = "fox" }]
```

This reads `tests/inputs/fox.txt`, compares stdout with `tests/expected/fox.out`,
and expects exit `0` and empty stderr. Renaming the input changes only its `[fixtures]`
declaration and the file itself. Expectations use stable case names, so input
renames do not require output renames. If the CLI prints filenames, review and
regenerate the affected expected bytes after an input rename. Renaming a case requires renaming its default
output or explicitly retaining the old filename with `stdout_file`.

The suite's `reference` is inherited by every case without a manual origin or
explicit reference. Names such as `cat` are local IDs, not platform detection.
The reference above explicitly selects macOS cat. Different implementations can
have separate `[references.NAME]` configurations, selected by suite `reference`
or case `origin.reference`. Changing the label alone never switches binaries.
No BSD/GNU fallback is performed; platform-specific differences still need declared
contracts and independent expected bytes.

Arguments are passed directly, without a shell, in the package directory.
`{ fixture = "fox" }` resolves to `tests/inputs/fox.txt` and automatically registers
that dependency for recording. For consecutive operands, use `{ fixtures = ["fox", "spiders", "bustle"] }`
to expand the list into separate arguments at that position. Order and repeated IDs
are preserved; an empty list adds no arguments. Both forms work in candidate and
reference arguments.
Prefer a shared argument list with options before file operands when both CLIs
accept it. Reserve reference argument overrides and their reasons for actual
interface differences. Literal strings are unchanged, including deliberately missing filenames in error tests.
Use `inputs = ["fixture_id"]` only for dependencies not mentioned in arguments or stdin.
An alias may name a subdirectory; `all = "."` names the entire inputs directory.
Directory dependencies include descendant files.

Choose `stdin = { mode = "pipe", text = "hello\n" }` for inline input, or
`stdin = { mode = "pipe", files = ["fox", "fox"] }` for ordered raw concatenation
without inserted separators. Use `stdin = { mode = "file", path = "fox" }` for
regular-file stdin. Both forms refer to declared fixture IDs. Omitted stdin is closed.

Override stdout with inline `stdout = "..."` or `stdout_file = "shared.out"`.
Override stderr with inline `stderr = "..."` or `stderr_file = "error.err"`.
For manual interface contracts, [substring expectations](#describe-interface-contracts-in-toml)
can check a diagnostic without fixing its surrounding formatting.
File overrides are relative to the expected directory, without an `expected/`
prefix. Omit `expect` when the defaults apply: exit `0`, stdout from
`<case-name>.out`, and empty stderr. Use an inline object for overrides, such as
`expect = { stdout_file = "shared.out" }`; omitted `exit` still means `0`.
Nonzero exit codes must be explicit. Bytes are compared without trimming, sorting,
newline conversion, or decoding. All default and explicit fixture files must exist.

For an exceptional layout, declare directories once, relative to `tests/`:

```toml
[paths]
inputs = "source"
expected = "golden"
```

Directories must not overlap; paths cannot be absolute, traverse parents, or use
symlinks. Catalog contexts and their workspace fixture helpers honor these overrides.
Standalone `context!()` and `fixtures!()` helpers retain the conventional directories.
Only `schema = 1` is supported; it uses the conventions described above.

## Customize a named case in Rust

Mark the catalog entry `execution = "rust"`. The automatic runner excludes it,
but reference recording still includes its recipe. In `tests/cli.rs`:

```rust,ignore
use cli_testing::{Context, Result, test_case};

#[test_case("tsv_b1_8")]
fn tsv_b1_8(cx: &mut Context) -> Result<()> {
    // BSD cut emits raw bytes; cut replaces incomplete UTF-8 sequences.
    cx.map_expected_stdout(|bytes| {
        String::from_utf8_lossy(bytes).into_owned().into_bytes()
    })?;
    Ok(())
}
```

The attribute resolves the consuming package's binary, reads the case and required
fixtures, calls the body, then executes the command and checks exit code, stdout,
and stderr. The wrapper is a normal zero-argument `#[test]` with the original
function name. It preserves `cfg` and `ignore` attributes. Synchronous functions
must take one named `&mut Context` parameter and return `()` or
`cli_testing::Result<()>`; async, unsafe, const, generic, `test`, and `should_panic`
combinations are rejected with compiler diagnostics.

Call `cx.run()?` for early execution and custom assertions on `std::process::Output`.
Repeated calls and final checks reuse that output. After an attempted execution,
arguments, environment, cwd, stdin, and expectations are frozen. Failed attempts
are not retried. A body error or panic fails the test and prevents subsequent
automatic execution. It does not undo an earlier explicit `run()`.

| Context method | Use |
| --- | --- |
| `args`, `env`, `current_dir`, `write_stdin` | Customize the invocation before running. `args` appends. |
| `checks` | Optional list of shared contracts; currently only `"help"`, expanding into `help_short` and `help_long`. |
| `fixtures` | Access package input and expected byte files. |
| `workspace` | Create an owned temporary cwd; subsequent calls reuse it. An existing workspace remains accessible after running. |
| `map_expected_stdout`, `expect_stderr`, `expect_exit` | Customize the contract before running. Actual output stays unchanged. |
| `run`, `check` | Capture once, or capture and assert the configured contract. |

Set `isolated = true` at the top of a catalog when a command creates or modifies files. Each candidate and each reference invocation gets its own temporary working directory. Declared file and directory operands are copied to their original `tests/...` paths. On Unix, copied operands retain hard-link relationships to other declared inputs in the same case. Assertions and stdin continue to load their original fixtures. The working directory is removed after execution.

Temporary resources created by `cx.workspace()` stay alive through execution and
final checks, then are cleaned up. Copy needed operands into that workspace before
running. A local temporary directory created only inside the customization body
would be dropped before automatic execution; use the context's workspace instead.
Unknown IDs, missing fixtures, and entries without `execution = "rust"` fail at
runtime with the catalog/case context. There is no separate Rust scenario registry.

## Keep involved scenarios in ordinary Rust

`#[cli_test]` injects a `&TestContext` into a native test without requiring a
catalog entry. Its `cmd()` provides an ordinary
`assert_cmd::Command`; `std_command()` provides a standard process command with the
same cwd and environment defaults. Standard commands leave stream wiring,
deadlines, signal handling, and child cleanup to the caller.

```rust,ignore
use assert_fs::prelude::*;
use cli_testing::{TestContext, cli_test};

#[cli_test]
fn creates_a_file(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = cx.workspace()?;
    workspace.cmd().arg("new").assert().code(0).stdout("").stderr("");
    workspace.child("new").assert("");
    Ok(())
}
```

The attribute generates a zero-argument `#[test]`, preserving the function name,
return type, `cfg`, and `ignore`. It accepts a synchronous, safe, nongeneric
function with one named `&TestContext` parameter. Ordinary Rust test return types
work, including `()` and `Result<(), E>`; errors and panics fail normally. Do not
combine it with `#[test]` or `#[should_panic]`. The body owns all execution and
assertions: the wrapper does not load a catalog, launch a command, or run final
checks. Pass `cx` to helpers that need commands, fixtures, or workspaces.

This example belongs to touch. A workspace exposes `assert_fs::ChildPath` through
`child()`, its directory through `path()`, and raw fixture copying through
`copy_input("source.txt", "nested/destination.txt")`. Workspaces are independent;
copying does not mutate committed fixtures. `TestContext::case(name)` also exposes
the prepared case API to manual tests; call `check()` yourself when using it.

The existing `context!()`, `cargo_bin_cmd!()`, `fixtures!()`, `Fixtures`, and
`command(binary, package_dir)` APIs remain available. Read expected fixtures before
starting a manually orchestrated process.

## Describe interface contracts in TOML

Keep straightforward argument checks beside the CLI's other cases. Give each case
a name that identifies the behavior, and explain the rule in `origin.manual`:

```toml
[[cases]]
name = "rejects_year_zero"
args = ["0"]
origin = { manual = "Calendar years must be in 1..=9999; year zero is invalid." }
expect = { exit = 2, stdout = "", stderr_contains = "0 is not in 1..=9999" }
```

This checks the exact status, empty stdout, and a diagnostic substring. It does not
require a Rust wrapper or an output fixture. Use deterministic inputs, one named
case per invocation, and a diagnostic that identifies the intended failure.
Choose the status from the CLI's contract: parser errors commonly use 2, while
runtime validation may use 65. Name related boundary cases consistently so their
inputs and expectations are easy to compare in a diff.

`stdout_contains` and `stderr_contains` match nonempty UTF-8 text as a contiguous
byte sequence. They do not decode, trim, normalize, or interpret captured output
as a regular expression. Each stream accepts exactly one matching mode: inline
exact bytes, an exact fixture, or a substring. Substring checks require a manual
origin and cannot use reference overrides or adaptations. Reference-recorded
cases remain byte-exact; `record` and `apply` never generate substring expectations.

Enable the shared help contract once at the top level of the catalog:

```toml
schema = 1
binary = "cal"
checks = ["help"]
```

This expands into `help_short` (`-h`) and `help_long` (`--help`). Both require exit
0, empty stderr, and stdout containing `Usage`. They use the usual command defaults
and suite environment overrides, have manual origins, and do not inherit a suite
reference. A catalog may contain only shared checks. Unknown checks, repeated
checks, and collisions with explicit case names are rejected. Commands such as
`true` and `false` keep their silent-status contracts instead of opting into help.

Expanded checks and explicit cases are individually discoverable and filterable:

```sh
cargo nextest run -p cal --profile ci -E 'test(=help_long) | test(=rejects_year_zero)'
cli-testing --suite buildins/cal/tests/cases.toml explain rejects_year_zero
```

`list` and `explain` show the effective invocation, matching modes, and rationale,
including expanded help checks. Failed assertions include the case name, failed
expectation, and manual rationale. `compare` runs manual cases against the candidate
without launching a reference. Existing catalogs retain exact matching and fixture
defaults unless they explicitly select a substring mode.

Use Rust for filesystem effects, variable metadata, logging, timing, signals, and
multi-command scenarios. For a catalog case that mutates files, use `#[test_case]`
and `cx.workspace()`; assert filesystem effects in the body and let the wrapper
verify status and streams. Find's unordered traversal fixtures remain native-owned
in `tests/expected/`; its interface catalog reserves `tests/contract-expected/`
through `[paths]`, so catalog ownership checks do not claim the legacy fixtures.

## Schema 1 reference

Unknown fields, duplicate or invalid names, missing files, absolute fixture paths,
parent traversal, and symlink fixture paths are rejected. Names use ASCII letters,
digits, `_`, and `-`. `binary` must match the owning Cargo package. Catalogs must
contain at least one explicit or expanded case. Input fixtures default to `inputs/`, expected fixtures
to `expected/`; `[paths]` overrides these directories.

| Table | Fields |
| --- | --- |
| Root | `schema = 1`, `binary`; `cases` and/or `checks`; optional `reference`, `fixtures`, `paths`, `env`, and `references`. |
| `fixtures` | Map of stable IDs to names relative to the inputs directory. `"."` names that entire directory. |
| `paths` | Optional `inputs` and `expected` directory names, defaulting to `inputs` and `expected`, relative to `tests/`. |
| `references.NAME` | Absolute `program`, exact Rust OS `platform` such as `macos` or `linux`; optional `env` string map and `version_args` argument array for version identity. |
| Case | `name`, `args`; optional `expect`, `origin`; optional `execution` (`toml` by default, or `rust`), `inputs`, `stdin`, `env`, `adapt`. |
| `stdin` | `mode = "pipe"` with either `text` (including empty) or nonempty `files`; or `mode = "file"` with `path`. |
| `expect` | Optional inline object. `exit` in 0–255 defaults to `0`, including when `expect` is omitted; one of `stdout` / `stdout_file` / `stdout_contains`, and one of `stderr` / `stderr_file` / `stderr_contains`. Contains modes require nonempty text and a manual origin. Omitted stdout defaults to `<case-name>.out`; omitted stderr defaults to empty. |
| `origin` | A known `reference` (inherited from the suite if omitted) or nonempty `manual` explanation. Reference recipes may override `args`, `exit`, `stderr` (inline text), and `env`. Overrides require `reason`, except an exit identical to the candidate's. |
| `adapt` | Requires a reference origin and a nonempty `reason`. Set `expected_stdout` to `"utf8-lossy"` to replace invalid UTF-8, `"strip-space-before-final-newline"` to remove one ASCII space immediately before the final LF, or `"ensure-leading-newline"` to prepend LF to nonempty reference output that begins with another byte. |

Reference status and stderr default to the candidate's declared contract.
For grep's no-match behavior, retain the default candidate exit `0`, declare
`origin.exit = 1`, and explain the difference. For a manual expectation, record its independent
specification or worked example; reference overrides and adaptations are invalid.

The TOML UTF-8 adaptation in [cut's catalog](../../../buildins/cut/tests/cases.toml)
and the Rust adaptation above both retain raw reference fixture bytes. Neither
transforms captured candidate output. Prefer an explicit Rust assertion for a
more involved contract instead of expanding TOML into a programming language.

## Defaults and reference workflow

Commands use the package cwd, `LC_ALL=C`, `TZ=UTC`, `NO_COLOR=1`, `TERM=dumb`, and
CLI logging disabled. Inherited `SANCTUARY_LOG_*` settings are removed first.
Catalog environment overrides apply in order: suite, case, then (for references
only) reference and origin. Other host environment variables are inherited.
Tests must not change the parent process's cwd or environment.

Catalog capture and `assert_cmd` commands have a 30-second child timeout. Catalog
capture preserves stdin transport and drains streams concurrently. Descendants
that retain pipes can still prevent capture from completing; `assert_cmd` also has
a blocked-stdin-writer limitation. Keep inputs small and use nextest's outer CI
timeout. Standard process commands have no automatic deadline. Workspaces isolate
files but are not host sandboxes. Catalogs and their reference commands are trusted
repository code. The legacy `Fixtures` API checks relative names but permits
symlinks; catalog fixture paths are stricter.

From the repository root, run `cargo nextest run -p PACKAGE --profile ci`.
Inspect a builtin recipe with
`cli-testing --suite buildins/PACKAGE/tests/cases.toml explain NAME`.

Use the [fixture workflow](../README.md) to list, explain, validate,
compare, and stage independent reference output. `apply` explicitly promotes a
reviewed recording after checking its inputs, catalog, executable identity, and
artifacts for staleness or conflicts. See the
[CLI testing skill](../../../.agents/skills/cli-testing/SKILL.md) for repository policy.

## Architecture

The [catalog model](../src/catalog.rs) is shared by tests and the reference tool.
The [runtime](../src/context.rs) owns preparation, resources, process capture, and
assertions. The [attribute crate](../macros/README.md) only generates a
wrapper around that runtime. [libtest-mimic registration](../src/harness.rs) gives each
automatic recipe its own test identity, while native Rust retains the normal test
harness. This keeps ownership and reference provenance visible without duplicating
parsers or introducing a scenario registry.

## Schema export contract

Add `"schema"` alongside `"help"` in the suite's top-level checks:

```toml
schema = 1
binary = "biggie"
checks = ["help", "schema"]
```

The harness expands this into `schema_export`, invokes the built executable with
`SANCTUARY_CLI_SCHEMA=1 --help`, and requires status 0 and empty stderr. It validates
JSON version 1, the suite's binary identity, and argument/subcommand arrays. It
requests file logging in a temporary directory and rejects any log files. This
contract needs no expected-output fixture or independent reference; recording
never captures it. `list`, `explain`, and `compare` use the same generated case.

The `true` and `false` suites use `checks = ["schema"]` because their ordinary
invocations ignore `--help`. Keep command-specific metadata assertions in native
tests; `assert_cli_schema(cmd, name)` returns the validated JSON for those tests.
The parser struct derives `cli_schema::Schema`; see the
[exporter integration](../../../utils/cli-schema/README.md).

Interface-only catalogs own help and schema checks. Their
`[paths] expected = "catalog-expected"` keeps fixture ownership separate from
existing native tests using `expected/`. No empty directory is required.
