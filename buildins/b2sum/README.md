# b2sum

Compute and verify BLAKE2b checksums.

## Hash a stream with a 128-bit digest

<!-- cli-example -->

```sh
printf abc | cargo run -q -p b2sum -- -l 128
```

The first field is `cf4ab791c62b8d2b2109c90275287816`. The dash identifies
standard input. Without `-l`, the digest is 512 bits. Supported lengths are
multiples of eight from 8 through 512. Zero selects 512.

Use `--tag` for BSD-style records, `-z` for NUL termination or `-c FILE`
to verify a manifest. Each record carries its own digest length. File input,
escaping, quiet reporting and failure statuses use the same checksum harness
as the SHA commands. The compression and output-length initialization follow
[RFC 7693](https://www.rfc-editor.org/rfc/rfc7693).

[Command index](../../README.md)
