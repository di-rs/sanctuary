# tty

Print the terminal device connected to standard input.

## Run tty

<!-- cli-example -->

```sh
cargo run -q -p tty --
```

A terminal input produces its device path and exit status 0. A pipe or redirected file produces `not a tty` and exit status 1. Use `-s`, `--silent`, or `--quiet` to test the status without printing.

[Command index](../../README.md)
