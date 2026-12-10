# readlink

Print the target stored in a symbolic link. Relative and dangling targets retain their spelling.

## Inspect a relative link

<!-- cli-example -->

```sh
work=$(mktemp -d ./readlink-example.XXXXXX)
ln -s payload "$work/shortcut"
cargo run -q -p readlink -- "$work/shortcut"
```

The example prints `payload`. With `-f` or `--canonicalize`, follow links and
resolve an absolute path, allowing a missing final component. `-e` or
`--canonicalize-existing` requires the entire path to exist. `-n` or
`--no-newline` omits the delimiter for one operand. `-z` or `--zero` selects
a NUL delimiter. Path failures return status 1 and processing continues.
Use `-v` or `--verbose` to print the diagnostic. Success exits 0 and invalid
arguments exit 2. GNU's missing-parent `-m` mode is outside this implementation.

[GNU readlink](https://www.gnu.org/software/coreutils/manual/html_node/readlink-invocation.html) · [All commands](../../README.md#commands)
