# shuf

Shuffle records or sample an integer range.

## Sample the same value with replacement

<!-- cli-example -->

```sh
printf 'red\n' | cargo run -q -p shuf -- -r -n3
```

Read newline-delimited input, use `-e` for literal operands, or `-i LO-HI` for an inclusive range of unsigned 64-bit integers. Set `-n` to cap the sample, `-r` to draw with replacement, or `-z` for NUL delimiters. Integer sampling stores at most one mapping per number drawn. File shuffles hold the source records in memory. Explicit random-source files are outside this implementation.

[GNU shuf reference](https://www.gnu.org/software/coreutils/manual/html_node/shuf-invocation.html) · [All commands](../../README.md#commands)
