# split

Divide a file into numbered or alphabetic pieces.

## Split a stream into two-line chunks

<!-- cli-example -->

```sh
work=$(mktemp -d)
printf 'one\ntwo\nthree\n' | cargo run -q -p split -- -l2 - "$work/part-"
```

Set `-l` to limit lines per file or `-b` to split at exact byte boundaries. Empty input creates no files. The default alphabetic suffix grows after `yz`. Use `-d` for numeric suffixes, `-a` for a fixed width, and `--additional-suffix` for a filename extension. Line mode scans and writes bounded input buffers, including when a single line exceeds the buffer size. Balanced chunk counts, filter programs, and line-preserving byte limits are outside this implementation.

[GNU split reference](https://www.gnu.org/software/coreutils/manual/html_node/split-invocation.html) · [All commands](../../README.md#commands)
