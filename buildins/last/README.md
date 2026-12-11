# last

Show login history and session durations from a wtmp database.

## Check an empty history without a timestamp footer

<!-- cli-example -->

```sh
touch history
cargo run -q -p last -- -f history --time-format notime
```

An empty database produces no session rows. On Linux the default path is
`/var/log/wtmp`. Supply one or more usernames or terminal names to filter
the newest sessions. The reader pairs logouts by terminal and accounts for
shutdowns and restarts between login records.

Use `-n` to limit the output, `-R` to omit remote hosts, `-w` to show complete
names and `-F` for full times. `--time-format` accepts `short`, `full`, `iso` and
`notime`. The command reads Linux or Darwin login records from a single file.
Runlevel events, failed-login databases, DNS resolution and date-range selection
are outside this scope.

[Command index](../../README.md)
