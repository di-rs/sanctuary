# pathchk

Check pathnames for portability and filesystem limits.

## Check a planned path

<!-- cli-example -->

```sh
cargo run -q -p pathchk -- --portability reports/build-01.log
```

A valid name produces no output and exits with status 0. The file need not exist.
Without options, the command checks host path and component lengths and looks
up existing ancestors. It reports invalid paths to stderr and exits with status 1.

Use `-p` to test the portable POSIX character set and limits of 14 bytes per
component and 255 bytes per path. Use `-P` to reject empty names and components
beginning with a dash. `--portability` enables both. Multiple paths are checked
in argument order.

[Command index](../../README.md)
