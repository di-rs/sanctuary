# diff

Compare two files and emit normal or unified differences.

## Review a line replacement

<!-- cli-example -->

```sh
work=$(mktemp -d)
printf 'build\n' > "$work/original"
printf 'test\n' | cargo run -q -p diff -- -u -L original -L updated "$work/original" -
```

Use normal format for line changes or `-u` for a patch with three context lines. `-U NUM` controls context, `-L LABEL` gives stable headers, `-q` reports differences without contents, and `-i` ignores ASCII case. NUL bytes select binary reporting unless `-a` forces text. Myers line matching trims common prefixes and suffixes. Beyond 1,024 edits the changed region becomes a replacement to bound memory. Exit statuses 0, 1 and 2 mean equal, different and error. Directory comparisons are outside this implementation.

[GNU diff reference](https://www.gnu.org/software/diffutils/manual/html_node/Invoking-diff.html) · [All commands](../../README.md#commands)
