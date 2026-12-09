# arch

Print the machine hardware name.

## Run arch

<!-- cli-example -->

```sh
cargo run -q -p arch --
```

The name comes from the kernel and matches `uname -m` on the same system. For example, a Linux host may report `x86_64` or `aarch64`. The command takes no operands.

[Command index](../../README.md)
