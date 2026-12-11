# column

Align text into a table or a column-first list.

## Align build results

<!-- cli-example -->

```sh
printf 'build passed\ntest failed\n' | cargo run -q -p column -- -t
```

Use `-t` to align whitespace-separated fields, `-s` to supply separator characters, or `-o` to change the output separator. Explicit delimiters preserve empty fields. Without `-t`, entries fill columns from top to bottom. Use `-x` to fill across rows, and `-c` to set the display width. Blank input lines are omitted. The command reads UTF-8 and measures Unicode display columns. JSON and named-column rendering are outside this implementation.

[column manual](https://man7.org/linux/man-pages/man1/column.1.html) · [All commands](../../README.md#commands)
