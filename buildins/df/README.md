# df

Report filesystem capacity, availability and inode usage.

## Identify a mount point

<!-- cli-example -->

```sh
cargo run -q -p df -- --output=target /
```

The header is `Mounted on` and the next line is `/`.
Give a path to query its filesystem. With no operands, Linux reads the
process mount namespace and macOS lists mounted volumes. By default the
table shows 1024-byte units. Use `-h` for binary units, `-i` for inodes,
`-P` for POSIX headings or `-T` for filesystem types.

For scripts, choose fields with `--output=source,fstype,size,used,avail,pcent,target`.
The inode fields are `itotal`, `iused`, `iavail` and `ipcent`. The percentage
uses the blocks available to ordinary users plus used blocks as its denominator.
Reserved blocks can make used plus available smaller than total capacity.
The command does not implement environment-selected display units or GNU
filtering by filesystem type.

[Command index](../../README.md)
