# sort

Sort records by byte value.

## Sort and deduplicate records

<!-- cli-example -->

```sh
printf 'z\na\nz\n' | cargo run -q -p sort -- -u
```

Sort records in C-locale byte order. Use `-n` for exact signed decimal prefixes of arbitrary length, `-f` for ASCII case folding, `-r` to reverse, `-u` to keep the first representative of each key, and `-z` for NUL-terminated data. The command stores the input in memory. Locale collation and key selection are outside this implementation.

[GNU sort reference](https://www.gnu.org/software/coreutils/manual/html_node/sort-invocation.html) · [All commands](../../README.md#commands)
