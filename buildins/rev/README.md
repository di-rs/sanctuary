# rev

Reverse the characters in each UTF-8 input line.

## Reverse a line of text

<!-- cli-example -->

```sh
printf 'rust\n' | cargo run -q -p rev --
```

The example prints `tsur`. A final record without a terminator stays unterminated. Each Unicode scalar moves independently, including combining marks. Invalid UTF-8 produces an error.

With no file operands, input comes from stdin. Files are read in order. Use `-0` or `--zero` to use NUL as the record separator. The command keeps one record in memory. Success exits with status 0. An input or output failure exits with status 1.

[util-linux reference](https://man7.org/linux/man-pages/man1/rev.1.html) · [All commands](../../README.md#commands)
