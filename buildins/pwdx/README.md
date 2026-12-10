# pwdx

Show each process’s working directory.

## Locate a process in a captured procfs tree

<!-- cli-example -->

```sh
mkdir -p snapshot/proc/42
ln -s /work/tree snapshot/proc/42/cwd
export SANCTUARY_SYSROOT=snapshot
cargo run -q -p pwdx -- 42
```

Pass a numeric PID or a path such as `/proc/42`. With several arguments, output follows argument order and includes each supplied PID or path. An unreadable process produces a diagnostic on stderr and a nonzero exit, while readable entries still print. On Linux the default source is the live procfs.

[Linux pwdx](https://man7.org/linux/man-pages/man1/pwdx.1.html) · [All commands](../../README.md#commands)
