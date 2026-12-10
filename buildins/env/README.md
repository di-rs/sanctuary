# env

Print the environment or execute a program with adjusted variables.

## Run env

<!-- cli-example -->

```sh
cargo run -q -p env -- -i MODE=test
```

The command prints `MODE=test` followed by a newline.

## Behavior

`-i` starts empty and `-u NAME` removes a variable. Add `NAME=VALUE` assignments, then an optional command and its arguments. `-C DIR` selects the working directory and `-0` prints NUL-separated records. A command inherits its input and output streams. Exit status is 125 for an env error, 126 when the command cannot execute, or 127 when it cannot be found.

By default, newline-separated output uses GNU coreutils 9.12 shell escaping for names and values. For example, `env -i MODE=a=b` prints `MODE='a=b'`. Set `QUOTING_STYLE=literal` in the calling environment to print raw bytes. The `-0` output and values passed to a child program always use the original bytes.

[Command index](../../README.md)
