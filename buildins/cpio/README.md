# cpio

Create, list, and extract archives in the SVR4 new ASCII format (`newc`). The reader also validates SVR4 checksum (`crc`) archives.

## Archive a file list

<!-- cli-example -->

```sh
printf 'ready\n' > status.txt
printf 'status.txt\n' | cargo run -q -p cpio -- -o -H newc --quiet -F bundle.cpio
```

The command writes `bundle.cpio`. Use `cpio -it -F bundle.cpio` to list it, or run `cpio -id -F /path/to/bundle.cpio` from an empty destination directory to extract it.

## Input and output

Creation reads relative names from stdin, separated by newlines or by NUL using `-0`. The archive goes to stdout unless `-F` supplies an output path. Extraction and listing read the archive on stdin by default. `--quiet` suppresses the block-count diagnostic.

New named archives use the directory’s creation permissions and the process umask. Replacing a regular archive retains its owner, group, ordinary permissions and Linux access ACL. If the caller cannot preserve that access, the original archive stays in place.

Regular files and directories are supported. Extraction preserves existing files and restores each directory entry’s archived ordinary permissions after writing its children. `-d` creates missing parents. Member paths must be relative and remain under the extraction directory. Hard links, symlinks, special files, legacy binary formats and pass-through mode are outside this interface. Each file can hold up to 4 GiB minus one byte. The reader limits a member name to 65,536 bytes including its NUL terminator.

[Command index](../../README.md)
