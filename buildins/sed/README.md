# sed

Edit byte streams with addressed commands and substitutions.

## Rename job states

<!-- cli-example -->

```sh
printf 'job: waiting\njob: done\n' | cargo run -q -p sed -- 's/waiting/ready/'
```

Scripts support numeric, final-line, and regex addresses, comma ranges and `!` inversion. Basic and extended bracket expressions accept control escapes such as `\t` and two-digit hexadecimal byte members such as `\x41`. Use `s` with numbered capture references, `&`, replacement escapes such as `\r` for carriage return, and flags `g`, `p`, `I`, or a match number. Additional commands include `p`, `d`, `q`, `=`, `h`, `g`, and `x`. Use `-n` to suppress automatic printing, `-E` for extended regexes, and repeated `-e` or `-f` for multiple scripts. Pattern backreferences, branching, regex reuse, and multiline commands are outside this implementation.

An unreadable input produces a diagnostic and exit status 2. Editing continues with the remaining inputs. A replacement that references a missing capture group fails before editing begins. A declared capture group that does not participate in a match expands to an empty string.

`--in-place=.bak` saves the original file under the backup name after the edited output is ready. The replacement preserves the original owner and group when the caller can assign them. On Linux, the replacement keeps the original file’s access ACL, including when its parent directory has a different default ACL. If ownership changes, `sed` clears its set-user-ID and set-group-ID bits.

[GNU sed reference](https://www.gnu.org/software/sed/manual/sed.html) · [All commands](../../README.md#commands)
