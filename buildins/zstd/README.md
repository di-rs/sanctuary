# zstd

Compress or decompress Zstandard streams and files.

## Compress a file

<!-- cli-example -->

```sh
printf 'build output\n' > log.txt
cargo run -q -p zstd -- -k log.txt
```

The command writes `log.txt.zst` and keeps `log.txt`. Use `-dc log.txt.zst` to restore the bytes on stdout. Use `-t` to check the encoded stream.

## File and stream behavior

With no files or with a `-` operand, the command reads stdin. `-c` selects stdout. Without `-c`, named files are written beside the input. An existing destination requires `-f`. Corrupt input fails validation and leaves any existing destination intact. Successful file conversion retains the source by default. `--rm` removes it. Multiple operands are processed in order. The encoder uses its default compression level and the decoder supports concatenated streams. The encoder writes frames with content checksums. Dictionary and training modes are outside this interface.

Named outputs inherit the input’s modification time and ordinary permissions. The command preserves its owner and group when the caller can assign them. On Linux, named outputs retain the source access ACL. If the source has none, the command removes any access ACL inherited from the output directory. Zstandard 1.5.4 copies the ordinary mode and may retain inherited entries.

[Command index](../../README.md)
