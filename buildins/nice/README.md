# nice

`nice` prints the current process's niceness or runs a command with an adjusted scheduling priority.

## Read the current niceness

<!-- cli-example -->

```sh
cargo run -q -p nice --
```

The output is a signed decimal number. A larger value means the process gets lower scheduling priority.

## Run a command

`nice -n 5 COMMAND ARG…` requests a niceness five points above the inherited value and executes the command. The default increment is ten. If the operating system denies the adjustment, the command still runs at the inherited priority and a diagnostic goes to stderr. The command's exit status is preserved. A missing command exits 127, an unexecutable command exits 126, and a utility error exits 125. Use `-n` or `--adjustment` to supply signed 32-bit increments.

[Command index](../../README.md)
