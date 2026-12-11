# gzip

Compress or decompress gzip streams and files.

## Compress a file

<!-- cli-example -->

```sh
printf 'build output\n' > log.txt
cargo run -q -p gzip -- -k log.txt
```

The command writes `log.txt.gz` and keeps `log.txt`. Use `-dc log.txt.gz` to restore the bytes on stdout. Use `-t` to check the encoded stream.

## File and stream behavior

With no files or with a `-` operand, the command reads stdin. `-c` selects stdout. Without `-c`, named files are written beside the input. An existing destination requires `-f`. Corrupt input fails validation and leaves any existing destination intact. Successful file conversion removes the source by default. When the source has multiple hard links, use `-k` to keep it or `-f` to replace the named link. `-k` retains it. Multiple operands are processed in order. The encoder uses its default compression level and the decoder supports concatenated streams. File names and timestamps are omitted from gzip headers.

Named outputs inherit the input’s modification time and ordinary permissions. The command preserves its owner and group when the caller can assign them. On Linux, named outputs retain the source access ACL. If the source has none, the command removes any access ACL inherited from the output directory. GNU gzip 1.12 and 1.13 copy the ordinary mode and may retain inherited entries.

For named file output, set-user-ID and set-group-ID inputs are skipped with status 2. A sticky input requires `-f`, which writes the output with ordinary permissions.

[Command index](../../README.md)
