# sync

Flush pending filesystem writes for the system or selected files.

## Run sync

<!-- cli-example -->

```sh
cargo run -q -p sync --
```

The command requests a system-wide flush and exits silently.

## Behavior

With file operands, the command opens each existing file and flushes its data and metadata. `-d` flushes file data, and Linux `-f` flushes each file's filesystem. File failures produce status 1 and remaining operands are attempted.

[Command index](../../README.md)
