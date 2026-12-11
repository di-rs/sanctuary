# utmpdump

Display the fields of binary system login records.

## Inspect an empty history file

<!-- cli-example -->

```sh
touch sessions
cargo run -q -p utmpdump -- sessions
```

The command identifies the input on standard error and produces no rows for an
empty file. Omit the path to read standard input. Each row includes its record
type, process ID, identifier, user, terminal, host, IP address and UTC timestamp.

Linux 384-byte and 400-byte records are detected from the file size. Darwin
utmpx files are recognized by their signature. When a stream has no known
length, the reader selects its native Linux record layout. Reverse conversion
and following a growing file are outside the supported read-only workflow.

[Command index](../../README.md)
