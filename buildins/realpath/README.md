# realpath

Resolve an absolute path by following symbolic links in filesystem order.

## Resolve the filesystem root

<!-- cli-example -->

```sh
cargo run -q -p realpath -- /
```

The example prints `/`. The parent directory must exist. A missing final entry,
including the target of a dangling symbolic link, can be resolved by default.
Use `-e` or `--canonicalize-existing` to require every component to exist.
`-q` or `--quiet` suppresses path diagnostics. `-z` or `--zero` separates
results with NUL. Each operand is attempted. Success exits 0, a path failure
exits 1 and invalid arguments exit 2. This implementation provides physical
resolution. GNU's logical and relative-output modes are outside its scope.

[GNU realpath](https://www.gnu.org/software/coreutils/manual/html_node/realpath-invocation.html) · [All commands](../../README.md#commands)
