# fold

Wrap lines to a fixed width.

## Wrap a line

<!-- cli-example -->

```sh
printf 'abcdefgh\n' | cargo run -q -p fold -- -w4
```

Wrap input at 80 columns by default. Set `-w` to choose a width, `-b` to count bytes, or `-s` to wrap at a space or tab where possible. In C-locale column mode, tabs move to the next tab stop, carriage returns reset the column and backspaces move it back. The command buffers one input line. Multibyte terminal display widths are outside this implementation.

In column mode, NUL consumes zero columns, matching GNU coreutils 9.12. GNU 9.1 counts NUL as one column. Byte mode counts NUL as one byte on both versions.

[GNU fold reference](https://www.gnu.org/software/coreutils/manual/html_node/fold-invocation.html) · [All commands](../../README.md#commands)
