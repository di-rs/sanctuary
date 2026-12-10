# lsns

List Linux namespaces and the processes visible in each one.

## Identify a process namespace

<!-- cli-example -->

```sh
mkdir -p snapshot/proc/42/ns
printf '42 (worker) S 1 1\n' > snapshot/proc/42/stat
ln -s 'pid:[4026531836]' snapshot/proc/42/ns/pid
export SANCTUARY_SYSROOT=snapshot
cargo run -q -p lsns -- -rn -p 42 -o TYPE,NS
```

The example prints `pid 4026531836`. Leave `SANCTUARY_SYSROOT` unset to inspect the running Linux system. Use `-t` to select a namespace type, `-p` to select a member process and `-o` to choose columns. The process count and representative PID reflect entries readable by the caller. Mounted namespaces without a visible member and tree views are outside this release.

[Linux lsns](https://man7.org/linux/man-pages/man8/lsns.8.html) · [All commands](../../README.md#commands)
