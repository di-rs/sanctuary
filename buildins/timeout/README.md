# timeout

Run a command with a deadline and optional kill grace period.

## Limit a subprocess

<!-- cli-example -->

```sh
cargo run -q -p timeout -- 2 /bin/sh -c 'printf ready'
```

Set a limit with optional `s`, `m`, `h`, or `d` suffix. At expiry, send TERM to the command and its original process group. In an interactive foreground job, Ctrl-Z suspends the monitored command and returns to the shell. Use `fg` to resume it. `-s SIGNAL` changes the first signal. The monitor forwards external signals such as `USR1` when selected. An external `ALRM` triggers the deadline, including with a zero duration. `CHLD` wakes the child-status check. `KILL`, `STOP`, `ILL`, `FPE`, and `SEGV` can be sent at the deadline but are excluded from external forwarding. `-k DURATION` schedules KILL if the command is still running. `--foreground` signals the immediate child only. Zero disables the deadline. A positive duration below timer resolution uses a one-nanosecond deadline or KILL grace period. A completed command keeps its status. A timed-out command normally reports 124, KILL reports 137, and `--preserve-status` returns the child result. Launch failures report 126 or 127.

[GNU timeout reference](https://www.gnu.org/software/coreutils/manual/html_node/timeout-invocation.html) · [All commands](../../README.md#commands)
