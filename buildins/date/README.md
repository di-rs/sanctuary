# date

Print the current time, format a timestamp or read a file’s modification time.

## Format a Unix timestamp

<!-- cli-example -->

```sh
cargo run -q -p date -- -u -d @0 +%FT%TZ
```

The example prints `1970-01-01T00:00:00Z`. Use `-d` with a signed Unix timestamp prefixed by `@`, an RFC 3339 instant, a calendar date, or a local `YYYY-MM-DD HH:MM:SS` value. Fractions on Unix timestamps may contain up to nine digits. Use `-r FILE` to select a file's modification time.

Use `-u` for UTC and `+FORMAT` for strftime-style conversions such as `%F`, `%T`, `%s`, `%N` and `%:z`. `-R` prints an email date. `--iso-8601` accepts date, hours, minutes, seconds and ns precision. Names use the C locale. Local zone labels print `UTC` for UTC and its IANA aliases, including `Etc/UCT`. Other local zones display their numeric offset. Relative-date expressions, ambiguous local clock changes, setting the system clock and GNU format extensions beyond the documented ones are outside the supported interface.

[GNU date](https://www.gnu.org/software/coreutils/manual/html_node/date-invocation.html) · [All commands](../../README.md#commands)
