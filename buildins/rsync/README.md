# rsync

Synchronize one local regular file or directory to a local receiver. Files of
equal size and modification time are skipped. Transferred files are written
beside their destination and then renamed into place.

## Copy a checkout file

<!-- cli-example -->

```sh
printf 'ready\n' > status
cargo run -q -p rsync -- -t status snapshot
```

The `snapshot` file now contains `ready`.

Use `-rltp src/ dest/` to transfer directory contents, symbolic links, file
times and permission bits. Without the source's trailing slash, an existing
receiver directory contains the source directory itself. A new receiver also
contains that directory when it has children to transfer or the destination
ends in `/`. Otherwise the empty directory takes the destination name.

`-n` checks the operation without writing. New directories take the source
access bits filtered by the receiver's umask. Existing directories keep their
permissions unless you use `-p`. `-u` leaves newer destination files in place,
`--ignore-existing` keeps any existing file, and `-I` disables quick checks.

`--exclude PATTERN` accepts glob patterns for names and transfer-relative
paths. A leading slash anchors the pattern at the transfer root, and a trailing
slash matches directories. For example, `--exclude /private.txt` skips an
explicitly named `path/private.txt`. A named `src` contributes `src/` to child
paths, while `src/` and `src/.` contribute only their contents. An absolute
source uses the same rules.

Remote transports, `--relative`, deletion, hard-link preservation, ACLs,
devices, archive mode and protocol compatibility are outside this
implementation. Receiver directory symlinks and recursive transfers into the
source tree fail before traversal.

[rsync manual](https://download.samba.org/pub/rsync/rsync.1) · [All commands](../../README.md#commands)
