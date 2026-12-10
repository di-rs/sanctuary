# expand

Replace tabs with enough spaces to reach the next tab stop.

## Align tab-separated fields

<!-- cli-example -->

```sh
printf 'ID\tNAME\n1\tAda\n' | cargo run -q -p expand -- -t 4
```

The names begin in the fifth column. The default tab width is eight. Use `-i` to expand only leading tabs before the first nonblank byte on each line. A backspace moves the column one place left, down to zero. A newline resets it.

Pass `-t 3,8` for explicit stops. A tab beyond the final stop becomes one space. Append `/N` to continue at multiples of N, or `+N` to continue every N columns from the final stop. A NUL byte is copied without advancing the column, as in GNU coreutils 9.12 with the C locale. Other ordinary bytes advance one column. Multiple files form one continuous stream. A dash reads stdin, as does omitting all filenames. A missing file produces a diagnostic and status 1 while the remaining files are processed.

[GNU expand](https://www.gnu.org/software/coreutils/manual/html_node/expand-invocation.html) · [All commands](../../README.md#commands)
