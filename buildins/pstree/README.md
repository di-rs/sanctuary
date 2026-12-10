# pstree

Draw the parent and child relationships in a Linux process table.

## Inspect a process and its child

<!-- cli-example -->

```sh
mkdir -p snapshot/proc/1 snapshot/proc/42
printf '1 (init) S 0 1\n' > snapshot/proc/1/stat
printf '42 (worker) S 1 1\n' > snapshot/proc/42/stat
export SANCTUARY_SYSROOT=snapshot
cargo run -q -p pstree -- -Ap
```

The example prints `init(1)---worker(42)`. Leave `SANCTUARY_SYSROOT` unset to inspect the running Linux system. Use `-p` to show process IDs, `-n` to order siblings by PID and `-T` to hide threads. Identical sibling trees collapse into a count unless `-c` is set. Choose ASCII with `-A` or Unicode with `-U`. Lines are limited to 132 columns unless `-l` is set. User selection and argument display are outside this release.

[Linux pstree](https://man7.org/linux/man-pages/man1/pstree.1.html) · [All commands](../../README.md#commands)
