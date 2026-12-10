# pmap

Inspect Linux process memory maps, including file-backed regions, private mappings, resident memory and dirty pages.

## Print the memory map of a captured process

<!-- cli-example -->

```sh
mkdir -p snapshot/proc/42
printf 'worker\0' > snapshot/proc/42/cmdline
printf '1000-2000 r-xp 00000000 00:01 1 /bin/worker\n' > snapshot/proc/42/maps
export SANCTUARY_SYSROOT=snapshot
cargo run -q -p pmap -- -q 42
```

By default `pmap` shows each mapping’s starting address, size in KiB, access permissions and filename. Use `-p` for the full path, `-x` for resident and dirty KiB from smaps, `-A LOW,HIGH` for a hexadecimal address range, and `-q` to omit totals and column headings. Pass multiple PIDs to print one report for each. Missing or unreadable processes yield exit status 42. The command supports Linux 64-bit address display; detailed kernel-field tables and device mode are outside its current scope.

[Linux pmap](https://man7.org/linux/man-pages/man1/pmap.1.html) · [All commands](../../README.md#commands)
