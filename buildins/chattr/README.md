# chattr

Add or remove Linux inode flags on files and directories.

## Exclude a file from dump backups

<!-- cli-example -->

```sh
touch sample
cargo run -q -p chattr -- +d sample
```

Use `chattr +d FILE` to exclude a file from dump, or `chattr -d FILE` to restore its previous eligibility. `+FLAGS`, `-FLAGS` and `=FLAGS` modify only the documented writable flag set. Filesystem and kernel capabilities govern which flags can be changed. Symbolic links and special files are rejected. Recursive changes, generations and project numbers are outside this implementation.

[Command index](../../README.md)
