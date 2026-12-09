# sed

Edit byte streams with addressed commands and substitutions.

## Rename job states

<!-- cli-example -->

```sh
printf 'job: waiting\njob: done\n' | cargo run -q -p sed -- 's/waiting/ready/'
```

Scripts support numeric, final-line, and regex addresses, comma ranges and `!` inversion. Use `s` with numbered capture references, `&`, and flags `g`, `p`, `I`, or a match number. Additional commands include `p`, `d`, `q`, `=`, `h`, `g`, and `x`. Use `-n` to suppress automatic printing, `-E` for extended regexes, and repeated `-e` or `-f` for multiple scripts. In-place editing replaces a regular file after a complete write, with an optional backup via `--in-place=.bak`. Pattern backreferences, branching, regex reuse, and multiline commands are outside this implementation.

[GNU sed reference](https://www.gnu.org/software/sed/manual/sed.html) · [All commands](../../README.md#commands)
