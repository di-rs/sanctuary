# paste

Merge corresponding lines from files or successive lines from standard input.

## Pair successive lines

<!-- cli-example -->

```sh
printf 'one\ntwo\nthree\n' | cargo run -q -p paste -- -d , - -
```

The example prints `one,two` and `three,` on separate lines. Each `-` consumes the next record from the same stdin stream. After a shorter input ends, its column remains empty.

Default output uses tabs between columns and newlines between rows. Use `-d LIST` to cycle delimiter bytes. Supported escapes include `\t`, `\n`, `\r`, `\b`, `\f`, `\v`, `\\`, and `\0` for an empty delimiter. Use `-s` to join each file into a separate row, and `-z` to read and write NUL-terminated records. Empty files produce an empty row in serial mode. Success exits with status 0. A file, delimiter or output failure exits with status 1.

[GNU Coreutils reference](https://www.gnu.org/software/coreutils/manual/html_node/paste-invocation.html) · [All commands](../../README.md#commands)
