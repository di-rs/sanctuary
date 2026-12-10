# lslocks

List locks held on files in a Linux system.

## Inspect the owner and byte range of a lock

<!-- cli-example -->

```sh
mkdir -p snapshot/proc
printf '1: POSIX ADVISORY WRITE 42 00:01:22 4 99\n' > snapshot/proc/locks
export SANCTUARY_SYSROOT=snapshot
cargo run -q -p lslocks -- -rn -o PID,MODE,START,END
```

The example prints `42 WRITE 4 99`. Leave `SANCTUARY_SYSROOT` unset to inspect the running Linux system. Select comma-separated columns with `-o`, filter by owner with `-p`, or use `-r -n` for machine-readable rows. An end of zero represents a lock extending to the end of the file. File sizes and paths depend on access to the owner's open descriptors. The lock holder and blocker relationship columns are outside this release.

[Linux lslocks](https://man7.org/linux/man-pages/man8/lslocks.8.html) · [All commands](../../README.md#commands)
