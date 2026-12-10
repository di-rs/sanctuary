# whoami

Print the account name of the effective user.

## Run whoami

<!-- cli-example -->

```sh
cargo run -q --bin whoami --
```

The account name associated with the process's effective UID appears on one line.

## Behavior

The system account database supplies the name. An unmapped effective UID produces a diagnostic and status 1.

[Command index](../../README.md)
