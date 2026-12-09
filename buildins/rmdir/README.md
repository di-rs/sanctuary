# rmdir

Remove empty directories. Each operand is attempted even when an earlier one fails.

## Remove an empty directory

<!-- cli-example -->

```sh
work=$(mktemp -d)
cargo run -q -p rmdir -- "$work"
```

With `-p` or `--parents`, remove each empty parent named by the operand,
stopping at the first failure. `--ignore-fail-on-non-empty` suppresses a
nonempty-directory error. Other filesystem errors produce a diagnostic and
status 1. Success exits 0 and invalid arguments exit 2. A symbolic link to a
directory must be removed with `unlink`.

[GNU rmdir](https://www.gnu.org/software/coreutils/manual/html_node/rmdir-invocation.html) · [All commands](../../README.md#commands)
