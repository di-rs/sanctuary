# awk

Filter text records and print selected fields. By default, each input line is a
record and runs of spaces and tabs separate fields. `$0` keeps the original
spacing, `$1` is the first field and `$NF` is the last.

## Select a column

<!-- cli-example -->

```sh
printf 'api ready\nworker idle\n' | cargo run -q -p awk -- '$2 == "ready" {print $1}'
```

Use `-F ':'` for a literal separator or `-F '[,:]'` for a regular expression.
An explicit `-F` takes precedence over `-v FS=...` in either order, matching macOS awk.
Set the output separator with `-v OFS=,`. Read multiple files in order or use
`-` for standard input. `NR` counts records across files, `FNR` counts within
one file and `NF` is the number of fields.

```sh
awk -F ':' '{print $1, $NF}' records.txt
awk '/error/' service.log
awk 'BEGIN {print "records"} END {print NR}' records.txt
```

This implementation supports UTF-8 input, literal strings, integer constants,
numeric and string comparisons, record regexes and comma-separated print
expressions. Arrays, arithmetic, variable assignment in actions, redirected
output, and user-defined functions are outside its grammar. Regexes use Rust
regex syntax. Errors exit with status 2.

[POSIX awk](https://pubs.opengroup.org/onlinepubs/9799919799/utilities/awk.html) · [All commands](../../README.md#commands)
