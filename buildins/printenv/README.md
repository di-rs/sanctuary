# printenv

Read named environment variables or list the process environment.

## Read a configured value

<!-- cli-example -->

```sh
export SANCTUARY_COLOR=amber
cargo run -q -p printenv -- SANCTUARY_COLOR
```

The example prints `amber`. Supply several names to read their values in operand order. An empty value produces an empty record. A missing variable contributes no output and sets the exit status to 1, even if a later variable exists. With no names, each record contains `name=value`. A newline-delimited listing uses GNU coreutils 9.12 shell escaping for names and values. With `MODE=a=b` in the environment, the listing displays `MODE='a=b'`, while `printenv MODE` prints `a=b`. Set `QUOTING_STYLE=literal` in the calling environment for an unquoted listing. Environment ordering depends on the process. Use `-0` or `--null` for NUL-terminated records and `--` before names that begin with a dash.

[GNU printenv](https://www.gnu.org/software/coreutils/manual/html_node/printenv-invocation.html) · [All commands](../../README.md#commands)
