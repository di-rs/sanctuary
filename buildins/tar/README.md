# tar

Create, list, or extract regular files and directories in tar archives. Add `-z` for a gzip-compressed archive.

## Create an archive

<!-- cli-example -->

```sh
printf 'ready\n' > status.txt
cargo run -q --manifest-path buildins/tar/Cargo.toml -- -czf bundle.tar.gz status.txt
```

The archive contains `status.txt`. List it with `tar -tzf bundle.tar.gz` or extract into an existing directory with `tar -xzf bundle.tar.gz -C output`.

## Files and directories

Select one mode with `-c`, `-t`, or `-x`. Set the archive path with `-f` or use `-` for stdout during creation and stdin during reading. Creation recursively includes regular files and directories in name order. Member operands on a list or extract command select the named files and their descendants. `-C` sets the source or extraction directory.

A new named archive uses the ordinary output-file permissions for its directory and the caller’s umask. Replacing a regular archive preserves its owner, group, ordinary permissions and, on Linux, its access ACL. Special permission bits are cleared. If tar lacks permission to retain the previous owner or group, or if writing fails, the old archive stays in place.

Extraction creates new files and directories under the selected directory. It rejects existing output files, symbolic links, hard links, special files, and absolute or parent-relative member names. Regular files and directories receive their archived ordinary permissions. For non-root callers, the process umask filters both. New directories stay accessible to their owner while tar writes their children, including under owner-write or owner-search masks that can stop GNU tar 1.35 before it creates a child. Tar applies directory permissions afterward. An explicit `.` directory entry also sets the extraction root’s final mode. An archive without that entry leaves the root’s mode intact. Ownership and extended attributes are omitted. If a later member fails, earlier completed files remain in the extraction directory.

[Command index](../../README.md)
