# taskset

Inspect the Linux CPU affinity of a task.

## Inspect a saved Linux process

<!-- cli-example -->

```sh
mkdir -p snapshot/proc/1
printf 'Cpus_allowed:	3\nCpus_allowed_list:	0-1\n' > snapshot/proc/1/status
export SANCTUARY_SYSROOT=snapshot
cargo run -q -p taskset -- -pc 1
```

With `-p PID`, print the hexadecimal CPU mask. Add `-c` for the CPU list and `-a` for every thread. The command reads the target’s procfs status. Setting affinity or launching commands with a new affinity is outside this implementation. Leave `SANCTUARY_SYSROOT` unset to read the running Linux system.

[Linux manual](https://man7.org/linux/man-pages/man1/taskset.1.html) · [Command index](../../README.md#commands)
