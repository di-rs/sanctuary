# prlimit

Report soft and hard Linux process resource limits.

## Inspect a saved Linux process

<!-- cli-example -->

```sh
mkdir -p snapshot/proc/1
printf 'Max open files            1024                 4096                 files\n' > snapshot/proc/1/limits
export SANCTUARY_SYSROOT=snapshot
cargo run -q -p prlimit -- -p 1 --nofile --raw --noheadings -o RESOURCE,SOFT,HARD
```

Use `-p PID` to inspect another process or omit it for the current process. Select a resource such as `--cpu` or `--nofile`, choose comma-separated columns with `-o`, and use `--raw --noheadings` for unaligned rows without a heading. Limit assignments and running a command with new limits are outside this implementation. Leave `SANCTUARY_SYSROOT` unset to read the running Linux system.

[Linux manual](https://man7.org/linux/man-pages/man1/prlimit.1.html) · [Command index](../../README.md#commands)
