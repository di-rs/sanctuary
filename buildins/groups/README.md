# groups

List group memberships for the current process or named accounts.

## Run groups

<!-- cli-example -->

```sh
cargo run -q -p groups --
```

Group names appear on one line, starting with the primary group.

## Behavior

With no arguments, the command reads the process's real, effective and supplementary groups. Each username operand produces a separate `user : group …` line. Unknown memberships are printed numerically and cause status 1.

[Command index](../../README.md)
