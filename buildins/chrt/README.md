# chrt

Inspect Linux scheduling policies and real-time priorities.

## Inspect a saved Linux process

<!-- cli-example -->

```sh
mkdir -p snapshot/proc/1
printf '1 (worker) S 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0\n' > snapshot/proc/1/stat
export SANCTUARY_SYSROOT=snapshot
cargo run -q -p chrt -- -p 1
```

Pass `-p PID` to show its Linux scheduling policy and real-time priority. Add `-a` to report all threads. `-m` prints Linux scheduler priority ranges. Changing policies or launching commands with a policy is outside this implementation. Leave `SANCTUARY_SYSROOT` unset to read the running Linux system.

[Linux manual](https://man7.org/linux/man-pages/man1/chrt.1.html) · [Command index](../../README.md#commands)
