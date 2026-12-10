# free

Display physical and swap memory from Linux `/proc/meminfo`. Read the available column to estimate how much memory another process can use.

## Report a memory snapshot in MiB

<!-- cli-example -->

```sh
mkdir -p snapshot/proc
printf 'MemTotal: 4096 kB\nMemFree: 1024 kB\nMemAvailable: 2048 kB\n' > snapshot/proc/meminfo
export SANCTUARY_SYSROOT=snapshot
cargo run -q -p free -- -m
```

The sample reports 4 MiB of RAM and 2 MiB available. Leave `SANCTUARY_SYSROOT` unset to inspect the running Linux system. The default unit is KiB. Use `-b`, `-m`, `-g` or `-h` to change display units. `-w` separates buffers and cache, and `-t` adds the RAM and swap totals. This release reports one sample per invocation.

[procps free](https://man7.org/linux/man-pages/man1/free.1.html) · [All commands](../../README.md#commands)
