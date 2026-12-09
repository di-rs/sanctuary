# basenc

Encode or decode binary data using an explicitly selected alphabet.

## Select an encoding

<!-- cli-example -->

```sh
printf Sanctuary | cargo run -q -p basenc -- --base64url
```

The example prints `U2FuY3R1YXJ5` followed by a newline. With no file, or with a file operand of `-`, the command reads standard input.

Choose one of `--base64`, `--base64url`, `--base32`, `--base32hex`, `--base16`, `--base2msbf`, `--base2lsbf`, `--base58`, or `--z85`. Binary modes differ in the order of bits within each byte. Base58 uses the Bitcoin alphabet and retains the whole value in memory. Z85 encodes groups of four bytes as five characters and rejects incomplete groups.

Use `-w COLS` or `--wrap=COLS` to change the default 76-column wrap. A width of zero disables wrapping and the final newline. Use `-d` or `--decode` to recover the original bytes. Decoding ignores line feeds and accepts concatenated padded records. `-i` or `--ignore-garbage` skips characters outside the alphabet.

Success exits with status 0. Invalid data and I/O errors exit with status 1. A decoder may emit a valid prefix before reporting malformed input. Argument errors exit with status 2.

[GNU basenc](https://www.gnu.org/software/coreutils/manual/html_node/basenc-invocation.html) · [All commands](../../README.md#commands)
