# mkfifo

Create named pipes with Unix permission modes.

## Create an event pipe

<!-- cli-example -->

```sh
work=$(mktemp -d)
cargo run -q -p mkfifo -- -m 640 "$work/events"
```

Create one or more FIFO nodes. By default their permissions are `0666` filtered by the process creation mask. An explicit `-m` accepts an octal or symbolic mode. Existing paths are preserved and produce a failing exit status. A reader and a writer can then open the pipe to exchange bytes.

[GNU mkfifo reference](https://www.gnu.org/software/coreutils/manual/html_node/mkfifo-invocation.html) · [All commands](../../README.md#commands)
