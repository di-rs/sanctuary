# who

List the user, terminal, login time and remote host recorded for each active session. The count view reports the number of sessions, including repeated users.

## Read a login database

From the repository root, inspect the sample with three active sessions.

<!-- cli-example -->

```sh
cargo run -q -p who -- -q buildins/who/tests/inputs/sessions.utmp
```

The example prints `zulu alfa zulu` and `# users=3`. Use `-H` for a heading row or omit `-q` to see terminal details. Times use the local timezone and English month names in the C locale.

With no operand the command reads the host’s login database. A missing default file produces an empty session list. Supply a filename to inspect a native-endian Linux utmp or an Apple utmpx database. The reader skips shutdown, login-prompt and terminated-session records. The supported data source is the file database.

For a database copied from a different ABI, pass `--format linux32` (384-byte records), `--format linux64` (400-byte records), or `--format darwin`. The override resolves files whose length fits both Linux layouts.

[GNU who](https://www.gnu.org/software/coreutils/manual/html_node/who-invocation.html) · [Login record formats](../../utils/cli-utmp/README.md) · [All commands](../../README.md#commands)
