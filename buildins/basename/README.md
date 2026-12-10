# basename

Print the final component of a pathname and optionally remove a suffix.

## Strip a filename extension

<!-- cli-example -->

```sh
cargo run -q -p basename -- src/main.rs .rs
```

The example prints `main`. Paths are treated as byte strings and may refer to nonexistent files. Trailing slashes are removed. A path made entirely of slashes produces `/`.

Use `-a` or `--multiple` to process several names. Use `-s SUFFIX` or `--suffix=SUFFIX` to strip a literal suffix from each name. A suffix equal to the entire name leaves the name intact. Use `-z` or `--zero` to terminate each result with NUL. Pass `--` before an operand that starts with a dash.

Passing more than two operands without a multiple-name option exits with status 1. An output error also exits with status 1. Missing operands and unknown options exit with status 2. Success exits with status 0.

[GNU basename](https://www.gnu.org/software/coreutils/manual/html_node/basename-invocation.html) · [All commands](../../README.md#commands)
