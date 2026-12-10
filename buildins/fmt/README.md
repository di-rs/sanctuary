# fmt

Join paragraphs and wrap text at word boundaries.

## Normalize wrapped prose

<!-- cli-example -->

```sh
printf 'read the\nnext line\n' | cargo run -q -p fmt -- -w32
```

The default width is 75 bytes. `-w` sets the width, `-s` keeps each input line separate, `-u` normalizes word gaps, and `-c` permits a different first-line margin. Paragraphs break on blank lines or changed indentation. Words wider than the limit remain intact. The formatter balances unused line widths and uses a greedy pass for large paragraphs. Its word breaks can differ from GNU fmt when multiple layouts fit. Internal tab gaps are expanded to spaces.

The exact-width packing case is checked against GNU coreutils 9.12. GNU 9.1 wraps those words earlier. A separate width case runs against the Linux system reference.

[fmt manual](https://www.gnu.org/software/coreutils/manual/html_node/fmt-invocation.html) · [All commands](../../README.md#commands)
