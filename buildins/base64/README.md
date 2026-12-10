# base64

Convert between binary data and RFC 4648 Base64 text.

## Encode a byte stream

<!-- cli-example -->

```sh
printf Sanctuary | cargo run -q -p base64 --
```

The example prints `U2FuY3R1YXJ5` followed by a newline. With no file, or with a file operand of `-`, the command reads standard input.

Use `-w COLS` or `--wrap=COLS` to change the default 76-column wrap. A width of zero disables wrapping and the final newline. Use `-d` or `--decode` to recover the original bytes. Decoding ignores line feeds and accepts concatenated padded records. The final record may omit padding when its unused bits are zero, as in GNU coreutils 9.5 and later. `-i` or `--ignore-garbage` skips characters outside the alphabet.

Success exits with status 0. Invalid data and I/O errors exit with status 1. A decoder may emit a valid prefix before reporting malformed input. Argument errors exit with status 2.

[GNU base64](https://www.gnu.org/software/coreutils/manual/html_node/base64-invocation.html) · [All commands](../../README.md#commands)
