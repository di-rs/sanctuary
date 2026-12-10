# vmstat

Report Linux process queues, virtual memory, swap, I/O and CPU activity.

## Count processes created since boot

<!-- cli-example -->

```sh
mkdir -p snapshot/proc
printf 'processes 124\n' > snapshot/proc/stat
export SANCTUARY_SYSROOT=snapshot
cargo run -q -p vmstat -- -f
```

Without options the first row reports activity averaged since boot. Its event rates use aggregate CPU ticks, matching Debian Bookworm’s procps-ng 4.0.2. Later rows use the sampling interval. Supply a delay in seconds and an optional count for repeated reports, for example `vmstat 1 5`. Use `-s` for labeled counters, `-a` for active and inactive memory, `-w` for a wider display with guest CPU time, and `-S k|K|m|M` to set memory units. Reports use Linux procfs. Disk, slab and partition reports are outside the supported interface.

[Linux vmstat](https://man7.org/linux/man-pages/man1/vmstat.1.html) · [All commands](../../README.md#commands)
