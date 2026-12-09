# cmp

Compare files or standard input byte by byte. Equal inputs produce no output.

## Check a saved result

<!-- cli-example -->

```sh
work=$(mktemp -d "${TMPDIR:-/tmp}/cmp-example.XXXXXX")
printf 'same bytes' > "$work/result"
printf 'same bytes' | cargo run -q -p cmp -- "$work/result" -
```

The example exits with status 0. Differences exit with status 1. Open, read, write, and argument errors exit with status 2. A missing second operand or an operand of `-` selects standard input.

By default the command reports the first difference using one-based byte and line numbers. Use `-s` (`--quiet`, `--silent`) for status alone, or `-l` (`--verbose`) for all differing byte positions and octal values. `-n LIMIT` bounds the bytes compared. `-i SKIP[:SKIP2]` or positional skip counts ignore leading bytes. Counts are decimal. The default report uses C-locale wording. Verbose column padding and EOF diagnostics can differ from GNU. The byte-display option `-b` and size suffixes are outside this interface.

[GNU Diffutils reference](https://www.gnu.org/software/diffutils/manual/html_node/Invoking-cmp.html) · [All commands](../../README.md#commands)
