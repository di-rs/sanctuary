# unlink

Remove a single file or symbolic link by name.

## Remove a temporary file

<!-- cli-example -->

```sh
work=$(mktemp -d "${TMPDIR:-/tmp}/unlink-example.XXXXXX")
printf 'temporary\n' > "$work/note"
cargo run -q -p unlink -- "$work/note"
```

The example removes the temporary file and leaves its enclosing directory in place. If the name is a symlink, its target remains accessible. Other hard links to the same file also remain valid.

Supply exactly one operand. Removing a missing name or a directory fails. Pass `--` before an operand that starts with a dash.

A filesystem error exits with status 1 and prints a diagnostic. A usage error exits with status 2; success exits with status 0.

[GNU unlink](https://www.gnu.org/software/coreutils/manual/html_node/unlink-invocation.html) · [All commands](../../README.md#commands)
