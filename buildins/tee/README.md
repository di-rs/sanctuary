# tee

Copy standard input to standard output and each named file as the bytes arrive.

## Copy a result to two destinations

<!-- cli-example -->

```sh
work=$(mktemp -d "${TMPDIR:-/tmp}/tee-example.XXXXXX")
printf 'test result\n' | cargo run -q -p tee -- "$work/result"
```

The example prints `test result` and writes the same line to the file. Existing files are truncated unless you pass `-a` or `--append`. With no files, `tee` copies stdin to stdout.

Use `-i` to ignore SIGINT. By default a broken pipe ends the command with status 141 and other failed outputs produce a diagnostic while copying continues. Use `-p` to continue when a downstream pipe closes. The modes of `--output-error=MODE` are `warn`, `warn-nopipe`, `exit`, and `exit-nopipe`. Failure to write a required destination exits with status 1.

[GNU Coreutils reference](https://www.gnu.org/software/coreutils/manual/html_node/tee-invocation.html) · [All commands](../../README.md#commands)
