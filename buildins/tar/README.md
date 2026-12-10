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

Extraction creates new files and directories under the selected directory. It rejects existing output files, symbolic links, hard links, special files, and absolute or parent-relative member names. File modes retain ordinary permission bits. After extracting children, directory entries receive their archived ordinary permissions. For a non-root caller, the process umask filters those directory permissions. Ownership and extended attributes are omitted. If a later member fails, earlier completed files remain in the extraction directory.

[Command index](../../README.md)
