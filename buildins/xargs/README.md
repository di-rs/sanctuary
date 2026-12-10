# xargs

Build bounded command argument lists from an input stream.

## Pass pathnames as literal arguments

<!-- cli-example -->

```sh
printf 'first file\0second\0' | cargo run -q -p xargs -- -0 -n1 /usr/bin/printf '[%s]\n'
```

The default parser handles blanks, quotes, and backslashes. Use `-0` for literal NUL-delimited arguments, `-d` for a custom delimiter, `-n` and `-s` to bound batches, `-I` for per-record substitution, and `-r` to skip empty input. Batch sizing accounts for the operating system limit, inherited environment and argument pointers. If the system still rejects a batch as too large, `xargs` retries smaller batches in order. A single ordinary item that cannot fit fails with status 1. Each replacement invocation stays intact. The command calls each executable directly. A nonzero child status becomes 123, status 255 stops processing with 124, a signal gives 125, and launch failures give 126 or 127. Execution is sequential. Parallel workers and logical-line batch limits are outside this implementation.

[GNU xargs manual](https://man7.org/linux/man-pages/man1/xargs.1.html) · [All commands](../../README.md#commands)
