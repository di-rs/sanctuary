# ts

Timestamp each line from standard input as it arrives. A space separates the timestamp from the original line. Input bytes, blank lines and a missing final newline are preserved.

## Timestamp a build log

<!-- cli-example -->

```sh
printf 'build\ntest\n' | cargo run -q -p ts -- -s '%H:%M'
```

The example prefixes both lines with `00:00` when they arrive in the first minute. With no arguments, the prefix shows the local month, day and wall-clock time. Pass a strftime format to select fields or supply a literal prefix. The `%.S`, `%.s` and `%.T` forms include six fractional digits.

Use `-s` to measure time since startup or `-i` to measure each interval between lines. Both use UTC to display elapsed durations. Add `-m` to measure elapsed time with a monotonic clock. The current interface supports input timestamping. Parsing timestamps already present in a line with moreutils’ `-r` is outside its scope.

[moreutils ts manual](https://manpages.debian.org/bookworm/moreutils/ts.1.en.html) · [All commands](../../README.md#commands)
