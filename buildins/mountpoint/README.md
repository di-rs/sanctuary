# mountpoint

Test whether a path is a filesystem mount point.

## Check the root filesystem

<!-- cli-example -->

```sh
cargo run -q -p mountpoint -- /
```

The root directory is a mount point. Use `-q` in scripts to test the result
silently. Status 0 means a mount point, 32 means an existing path is outside a
mount boundary, and 1 indicates a lookup error.

Use `-d` to print the mount’s major and minor device numbers. Use `-x` with a
block device to inspect its device numbers directly. By default the final symbolic
link is followed. `--nofollow` tests the link itself. Linux reads mountinfo so
bind mounts can be identified even when they share a device number. An unreadable
mount table produces status 1.

[Command index](../../README.md)
