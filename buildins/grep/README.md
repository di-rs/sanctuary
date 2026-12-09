# grep

`grep` searches UTF-8 text for lines matching a Rust regular expression.

## Find matching lines

From the repository root:

<!-- cli-example -->

```sh
printf 'red\nblue\n' | cargo run -q -p grep -- blue
```

The output is `blue`.

## Arguments and options

| Argument or option | Meaning |
| --- | --- |
| `PATTERN` | Required Rust regular expression. |
| `FILES...` | Input files; default `-` reads non-terminal stdin. |
| `-i, --insensitive` | Ignore case. |
| `-r, --recursive` | Search nested files. |
| `-c, --count` | Count selected lines, not individual occurrences. |
| `-v, --invert-match` | Select nonmatching lines. |
| `--verbose` | Increase stderr logging verbosity; repeatable. Default threshold is error. |
| `-q, --quiet` | Decrease stderr logging verbosity; repeatable; conflicts with `--verbose`. |
| `-h, --help` | Print help. |
| `-V, --version` | Print version. |

## Before using it

The pattern follows Rust regular-expression syntax. Input must be UTF-8. Exit
status is 0 when a line is selected, 1 when no line is selected, and 2 for an
error. A missing file produces a diagnostic and status 2 even if another operand
contains a match. SIGINT uses the operating system's default interruption
behavior. [GNU grep manual](https://www.gnu.org/software/grep/manual/grep.html)

Tutorial credit: [Command Line Applications in Rust](https://rust-cli.github.io/book/tutorial/packaging.html).

## Test notes

The [case catalog](tests/cases.toml) compares exit status and output against
macOS `/usr/bin/grep`. Stdin recipes list input files in concatenation order.

The retained recursive-count fixture uses explicit operands in its historical
order so its bytes do not depend on directory enumeration. Native traversal,
signal, logging, and temporary-filesystem scenarios remain in
[tests/cli.rs](tests/cli.rs).

[All commands](../../README.md)
