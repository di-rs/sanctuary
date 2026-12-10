# zipinfo

Inspect a ZIP archive without decompressing its members. List names for a script, check compression ratios or inspect the permissions recorded by a Unix producer.

## List selected members

<!-- cli-example -->

```sh
cargo run -q -p zipinfo -- -1 buildins/zipinfo/tests/inputs/archive.zip 'dir/*'
```

The fixture contains a compressed file and a directory entry under `dir/`. Quote wildcards so the command receives the pattern.

With no flags, the command prints the archive header, short member details and totals. Use `-h` for the header, `-t` for totals and `-s` for short details. Named selections suppress the default header and totals. Use `-2ht` to combine names, header and totals. An unmatched pattern returns status 11.

The reader seeks directly to the central directory of a single-volume, classic ZIP file. ZIP64, split archives, self-extracting prefixes and extended timestamp fields are outside its scope. Displayed times are the DOS timestamps recorded in the directory. The short listing targets Unix-produced archives. Permissions and creator labels from other platforms have limited support.

[Command index](../../README.md)
