# pv

Copy a stream while reporting its progress.

## Copy the first two records

<!-- cli-example -->

```sh
printf 'first\nsecond\nthird\n' | cargo run -q -p pv -- -qlSs 2
```

The example copies the first two newline-terminated records to stdout. A trailing unterminated fragment passes through at EOF and adds zero to the record count. The default unit is bytes. Use `-0` for NUL-terminated records, or `-l` for lines. Named files and `-` for stdin are processed in order.

On a terminal, stderr shows the count, elapsed time, and percentage when a total is known. `-N NAME` labels the display. `-n` emits a percentage per line for another process, while `-nb` emits counts. Use `-i SECONDS` to adjust the refresh interval, `-f` to display redirected progress, or `-q` to suppress it. Stream data always goes to stdout.

Supply an expected total with `-s SIZE`. In byte mode, regular file operands supply their sizes automatically. `-S` stops copying at the expected count. The `-L BYTES` option bounds the average transfer rate in bytes per second. Counts accept integer binary suffixes K, M, G, and T. The terminal uses a compact text display.

[Pipe Viewer manual](https://www.ivarch.com/programs/pv.shtml) · [All commands](../../README.md#commands)
