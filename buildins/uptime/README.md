# uptime

Display Linux uptime, the local boot time or current system load averages.

## Read elapsed time from a snapshot

<!-- cli-example -->

```sh
mkdir -p snapshot/proc
printf '7260.45 4000.00\n' > snapshot/proc/uptime
export SANCTUARY_SYSROOT=snapshot
cargo run -q -p uptime -- -p
```

The result is `up 2 hours, 1 minute`. Leave `SANCTUARY_SYSROOT` unset to read the running Linux system. Use `-s` for the local boot time recorded in `/proc/stat`. The default report uses the current local clock, uptime, logged-in sessions and the one-, five- and fifteen-minute load averages. A missing login database yields zero sessions.

[procps uptime](https://man7.org/linux/man-pages/man1/uptime.1.html) · [All commands](../../README.md#commands)
