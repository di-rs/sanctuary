# findmnt

Find mounted filesystems by path, source or filesystem type.

## Identify the root mount

<!-- cli-example -->

```sh
cargo run -q -p findmnt -- -n -o TARGET -M /
```

The command prints `/`. Use `-T PATH` for the filesystem containing a path
and `-M PATH` for an exact mount point. `-S` filters by device or source and
`-t` accepts a comma-separated list of filesystem types. Exit status 1 means
that no entry matched or the lookup failed.

The default flat table contains `TARGET`, `SOURCE`, `FSTYPE` and `OPTIONS`.
Choose fields with `-o`, including `FSROOT` for the root of a bind mount.
`-J` writes JSON, `-r` writes raw columns with escaped spaces, and
`-n` omits headings. Use `-F FILE` to inspect a captured Linux mountinfo table.
macOS uses its mounted volumes and reports the read-only or read-write option.
Live polling, fstab input and tree-shaped reports are outside this implementation.

[Command index](../../README.md)
