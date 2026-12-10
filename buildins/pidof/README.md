# pidof

Find Linux processes by executable name and print their PIDs.

## Look up an executable in a process snapshot

<!-- cli-example -->

```sh
mkdir -p snapshot/proc/42
printf '42 (worker) S 1 1\n' > snapshot/proc/42/stat
printf '/usr/bin/worker\0' > snapshot/proc/42/cmdline
export SANCTUARY_SYSROOT=snapshot
cargo run -q -p pidof -- -s worker
```

The command prints `42`. With `SANCTUARY_SYSROOT` unset it searches the running Linux system. Pass several program names to search for each in order. `-s` selects one matching PID, `-q` suppresses output, `-o IDS` omits comma-separated PIDs, and `-x` includes script names. The exit status is 0 when at least one process matches and 1 when none match. Thread listing and root-directory filtering are outside this release.

[Linux pidof](https://man7.org/linux/man-pages/man1/pidof.1.html) · [All commands](../../README.md#commands)
