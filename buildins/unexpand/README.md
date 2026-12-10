# unexpand

Compress runs of spaces and tabs while preserving their byte-column alignment.

## Compress indentation

<!-- cli-example -->

```sh
printf '        item\n' | cargo run -q -p unexpand --
```

The output contains one tab before `item`. By default only initial blank runs change, at eight-column stops. Use `-a` to convert blanks throughout the line. A single space inside text stays a space. Existing tabs in a blank run participate in the conversion.

Use `-t N` for a fixed tab width or `-t 3,8` for explicit positions. A final `/N` continues at multiples of N. A final `+N` spaces later positions relative to the last explicit stop. Supplying `-t` enables conversion throughout the line. With `--first-only`, conversion ends at each line’s first nonblank byte.

Column counting follows the C locale. A NUL byte is copied without advancing the column. Newlines reset the column and backspaces move it left, down to zero. Multiple files form one continuous input stream. Use `-` for stdin, or omit all files. A missing file produces a diagnostic and status 1 while the remaining files are processed.

[GNU unexpand](https://www.gnu.org/software/coreutils/manual/html_node/unexpand-invocation.html) · [All commands](../../README.md#commands)
