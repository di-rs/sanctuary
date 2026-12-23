# sdev

`sdev` runs Sanctuary's development tools from the current checkout. Install
the launcher with uv and Make, add the installation directory to your shell
path, then check a CLI.

```sh
make install-local
export PATH="$HOME/.local/bin:$PATH"
sdev check echo
```

Set `PREFIX=/path` when running Make to use another prefix. Without a global
installation, run `uv run --locked sdev` before the same arguments. The package
name is `sanctuary-dev`.

| Command | What it runs |
| --- | --- |
| `sdev check echo` | `cli-check verify echo` runs policy, formatting, Clippy and native tests. |
| `sdev index` | `cli-check index` refreshes the root README’s command index from Cargo metadata. |
| `sdev test --suite buildins/echo/tests/cases.toml list` | `cli-testing` reads the package's fixture catalog. |
| `sdev bench buildins/echo/benches/cli-bench.toml --list` | `cli-bench` lists the benchmark suite's cases. |
| `sdev record echo no-newline` | `cli-record` films the selected demo for the PR. |
| `sdev local start` | `local-dev` starts the worktree playground. |
| `sdev boxie run script.sh` | `local-dev boxie` runs a script on this worktree's Boxie. Start it with `sdev boxie up`. |
| `sdev check-boxie echo` | `cli-check boxie` runs a CLI's own tests [in Boxie sandboxes](../cli-check/README.md#run-tests-in-boxie). |
| `sdev check-pr --body-file pr.md` | `cli-check check-pr` checks the recording evidence in a PR description. |

Use `sdev COMMAND --help` for the delegate's options. Cargo runs the fixture
tool with the workspace lockfile, and uv selects the Python tools from the
workspace. The first invocation can build the Rust tool or install Python
dependencies.

Inside a worktree, relative paths start from the directory where you invoked
`sdev`. From elsewhere, `sdev --root /path/to/sanctuary COMMAND` runs from
that checkout's root. See the [CLI development guide](../../docs/cli-development.md)
for toolchain setup and the [standalone tool index](../../README.md#development-tools)
for each command's documentation.
