# hostname

Print the running system's host name.

## Run hostname

<!-- cli-example -->

```sh
cargo run -q --bin hostname -- -s
```

The first component of the configured hostname appears on one line.

## Behavior

The default prints the kernel's full node name. `-s` or `--short` truncates at the first dot. Only local, read-only queries are supported.

[Command index](../../README.md)
