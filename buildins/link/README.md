# link

Create a second hard link to an existing file. Both names refer to the same file contents.

## Give a file a second name

<!-- cli-example -->

```sh
work=$(mktemp -d "${TMPDIR:-/tmp}/link-example.XXXXXX")
printf 'shared bytes\n' > "$work/source"
cargo run -q -p link -- "$work/source" "$work/alias"
```

Read either name to see `shared bytes`. Changes through either name are visible through the other. The destination must be a new directory entry on the same filesystem as the source.

Supply exactly two operands in source, destination order. An existing destination, including a directory, causes the operation to fail. On Unix a source symlink is hard-linked as a symlink. Pass `--` before an operand that starts with a dash.

A filesystem error exits with status 1 and prints a diagnostic. A usage error exits with status 2; success exits with status 0.

[GNU link](https://www.gnu.org/software/coreutils/manual/html_node/link-invocation.html) · [All commands](../../README.md#commands)
