# dirname

Print the directory portion of one or more pathnames.

## Find parent directories

<!-- cli-example -->

```sh
cargo run -q -p dirname -- src/bin/main.rs Cargo.toml
```

The example prints `src/bin` and `.` on separate lines. The command operates on the path text, so the file does not have to exist. It preserves interior components such as `..` and repeated separators within the parent.

A bare name or an empty operand produces `.`. A path made entirely of slashes produces `/`. Use `-z` or `--zero` for NUL termination when a name can contain a newline. Pass `--` before an operand that starts with a dash.

An output error exits with status 1. A usage error exits with status 2; success exits with status 0.

[GNU dirname](https://www.gnu.org/software/coreutils/manual/html_node/dirname-invocation.html) · [All commands](../../README.md#commands)
