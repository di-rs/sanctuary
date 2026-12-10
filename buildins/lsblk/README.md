# lsblk

List Linux block devices and their partition sizes.

## Inspect a block device

<!-- cli-example -->

```sh
mkdir -p snapshot/sys/block/disk0
printf '8:0\n' > snapshot/sys/block/disk0/dev
printf '2048\n' > snapshot/sys/block/disk0/size
cargo run -q -p lsblk -- --sysroot snapshot -b -r -n -o NAME,SIZE,TYPE
```

Run `lsblk -b -o NAME,SIZE,TYPE` to inspect the host or pass a mount snapshot to
`--sysroot`. The command reports whole disks and partitions, their identifiers,
sizes, read-only state, model, vendor, mount points and available udev filesystem
attributes. Use `-d` for whole devices, `-l` for a flat table, `-r` for raw
columns, `-P` for quoted pairs or `-J` for a flat JSON array. Device mapper
dependency graphs, RAID membership relationships and filesystem probing are
outside this scope.

[Command index](../../README.md)
