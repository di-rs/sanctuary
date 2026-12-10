# getfattr

Read extended attributes and their byte values.

## List user attributes on a file

<!-- cli-example -->

```sh
touch sample
cargo run -q -p getfattr -- -d sample
```

Extended attribute names and values are read directly from the filesystem. Use `-n NAME` for one attribute, `--only-values` for raw bytes, or `-e hex` and `-e base64` for encoded output. The default listing selects the user namespace. Use `-m -` to include every namespace or supply a regular expression. `-h` inspects a symbolic link itself. Recursive traversal and restore-file generation are outside this implementation.

[Command index](../../README.md)
