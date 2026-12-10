# printenv

Read named environment variables or list the process environment as raw bytes.

## Read a configured value

<!-- cli-example -->

```sh
export SANCTUARY_COLOR=amber
cargo run -q -p printenv -- SANCTUARY_COLOR
```

The example prints `amber`. Supply several names to read their values in operand order. An empty value produces an empty record. A missing variable contributes no output and sets the exit status to 1, even if a later variable exists. With no names, each record contains `name=value`. Environment ordering depends on the process. Use `-0` or `--null` for NUL-terminated records and `--` before names that begin with a dash.

[GNU printenv](https://www.gnu.org/software/coreutils/manual/html_node/printenv-invocation.html) · [All commands](../../README.md#commands)
