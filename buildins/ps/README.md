# ps

Print Linux process IDs, names, CPU time and argument lists from procfs.

## Print the name of one process

<!-- cli-example -->

```sh
mkdir -p snapshot/proc/42
printf '42 (worker) S 1 42 42 0\n' > snapshot/proc/42/stat
export SANCTUARY_SYSROOT=snapshot
cargo run -q -p ps -- -p 42 -o comm=
```

This prints `worker`. On a running Linux host, omit `SANCTUARY_SYSROOT` to read the live process table. Without selectors, `ps` lists processes with the caller's effective user ID and controlling terminal. Select the entire table with `-e`, a comma-separated list of process IDs with `-p`, children with `--ppid`, or executable names with `-C`.

Use `-o pid,ppid,comm,args` to choose columns. Other fields include `pgid`, `sid`, `ni`, `state`, `tty` and `time`. Append `=Title` to rename a heading or leave every heading empty to suppress the heading row. The exit status is 1 when no processes match. The supported interface covers process selection and columns. BSD option bundles, thread displays and sorting are outside its current scope.

[Linux ps](https://man7.org/linux/man-pages/man1/ps.1.html) · [All commands](../../README.md#commands)
