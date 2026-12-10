# lz4

Compress streams and inspect compressed data with the LZ4 frame format.

## Decode a build log

<!-- cli-example -->

```sh
cargo run -q -p lz4 -- -dc buildins/lz4/tests/inputs/native.lz4
```

Use `lz4 -z input output.lz4` to create a file, `lz4 -dc output.lz4` to read it or `lz4 -t output.lz4` to validate the entire stream. File inputs are preserved. An explicit output path is published after verification completes. Use `-f` to replace an existing regular file.

The encoder searches for matches in independent 64 KiB blocks and writes a checksum over the uncompressed content. The decoder handles linked and independent blocks up to 4 MiB, block and content checksums, declared content sizes, concatenated frames and skippable frames. External dictionaries, legacy framing, recursive processing and compression-level switches are outside this implementation.

[Frame and block specifications](https://github.com/lz4/lz4/tree/dev/doc) · [Command index](../../README.md)
