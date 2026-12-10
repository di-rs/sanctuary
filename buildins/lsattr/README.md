# lsattr

List Linux inode flags for files and directories.

## Inspect a file’s inode flags

<!-- cli-example -->

```sh
touch sample
cargo run -q -p lsattr -- -d sample
```

Use `lsattr -d PATH` to inspect a directory itself or `lsattr DIRECTORY` to list its immediate entries. `-a` includes hidden entries. The flag columns follow the e2fsprogs 1.47.0 order. Inspection requires a Linux filesystem that supports the inode flag ioctl. Recursive listing, generations and project numbers are outside this implementation.

[Command index](../../README.md)
