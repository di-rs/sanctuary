# getconf

Query system and filesystem configuration limits.

## Run getconf

<!-- cli-example -->

```sh
cargo run -q -p getconf -- CHAR_BIT
```

This prints the number of bits in one byte.

Use `getconf NAME` to read a system value. Supported names are `CHAR_BIT`, `LONG_BIT`, `ARG_MAX`, `CHILD_MAX`, `CLK_TCK`, `NGROUPS_MAX`, `OPEN_MAX`, `PAGE_SIZE`, `PAGESIZE` and `STREAM_MAX`. Linux also provides `_NPROCESSORS_CONF` and `_NPROCESSORS_ONLN`.

Use `getconf NAME PATH` with `LINK_MAX`, `NAME_MAX`, `PATH_MAX`, `PIPE_BUF`, `MAX_CANON` or `MAX_INPUT`. An indeterminate limit prints `undefined`. Unknown names and failed lookups produce a diagnostic and exit status 1. Listing all values with `-a` and selecting a specification with `-v` are outside this implementation.

[Command index](../../README.md)
