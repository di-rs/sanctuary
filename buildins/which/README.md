# which

Find regular executable files using the process search path.

## Check a shell path

<!-- cli-example -->

```sh
cargo run -q -p which -- /bin/sh
```

The example prints `/bin/sh` when the shell is executable. A bare name is searched in each directory in `PATH`; use `-a` or `--all` for all matching entries. A slash in the operand requests that path directly. Relative and empty search entries are resolved from the current directory. With `PATH` unset, only explicit paths can match. The lookup checks effective execute permission and follows symlinks. Shell aliases, functions and builtins belong to the invoking shell. Exit status is 0 when all names match and 1 when any is missing. Remaining operands are still processed.

[Debian which](https://manpages.debian.org/bookworm/debianutils/which.debianutils.1.en.html) · [All commands](../../README.md#commands)
