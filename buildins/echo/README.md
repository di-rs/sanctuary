# echo

`echo` prints its text arguments separated by spaces.

## Print a greeting

From the repository root:

<!-- cli-example -->

```sh
cargo run -q -p echo -- hello world
```

The output is `hello world` followed by a newline.

## Arguments and options

| Argument or option | Meaning |
| --- | --- |
| `TEXT...` | Text arguments to print, joined with spaces. |
| `-n` | Omit the final newline. |
| `--` | End option parsing so later arguments may start with a hyphen. |
| `-h, --help` | Print help. |
| `-V, --version` | Print version. |

## Before using it

Reference: [GNU echo](https://www.gnu.org/software/coreutils/manual/html_node/echo-invocation.html).
With no arguments, the command writes one newline. With only `-n`, it writes nothing. Arguments retain their original bytes. Backslashes are literal.

## Test notes

The catalog compares against macOS `/bin/echo`. The `-n` fixtures intentionally
have no final newline.

[All commands](../../README.md)
