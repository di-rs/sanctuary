# users

List login names in sorted order. Repeated names represent distinct active sessions.

## Read a login database

From the repository root, inspect the sample with three active sessions.

<!-- cli-example -->

```sh
cargo run -q -p users -- buildins/users/tests/inputs/sessions.utmp
```

The example prints `alfa zulu zulu`. With an empty login database it prints no bytes.

With no operand the command reads the host’s login database. A missing default file produces an empty session list. Supply a filename to inspect a native-endian Linux utmp or an Apple utmpx database. The reader skips shutdown, login-prompt and terminated-session records. The supported data source is the file database.

For a database copied from a different ABI, pass `--format linux32` (384-byte records), `--format linux64` (400-byte records), or `--format darwin`. The override resolves files whose length fits both Linux layouts.

[GNU users](https://www.gnu.org/software/coreutils/manual/html_node/users-invocation.html) · [Login record formats](../../utils/cli-utmp/README.md) · [All commands](../../README.md#commands)
