# timeout

Run a command with a deadline and optional kill grace period.

## Limit a subprocess

<!-- cli-example -->

```sh
cargo run -q -p timeout -- 2 /bin/sh -c 'printf ready'
```

Set a limit with optional `s`, `m`, `h`, or `d` suffix. At expiry, send TERM to the command process group. `-s SIGNAL` changes the first signal, and `-k DURATION` schedules KILL if the command is still running. `--foreground` signals the immediate child only. Zero disables the deadline. A completed command keeps its status. A timed-out command normally reports 124, KILL reports 137, and `--preserve-status` returns the child result. Launch failures report 126 or 127.

[GNU timeout reference](https://www.gnu.org/software/coreutils/manual/html_node/timeout-invocation.html) · [All commands](../../README.md#commands)
