# mv

Move a file, directory or symbolic link with a filesystem rename.

## Rename a file

<!-- cli-example -->

```sh
work=$(mktemp -d ./mv-example.XXXXXX)
printf 'contents' > "$work/draft"
cargo run -q -p mv -- "$work/draft" "$work/final"
```

Provide a source and destination, or several sources followed by an existing destination directory. A directory receives each source under its current name. Use `-T` or `--no-target-directory` to treat the destination as a file name.

By default, an existing file is replaced without prompting. `-f` or `--force` explicitly selects this behavior. `-n` or `--no-clobber` skips existing destinations using the operating system's atomic rename-without-replacement operation. Moving a symbolic link moves the link itself. A failure on one source allows later source operands to run. When two sources have the same destination name, the first successful move keeps that name.

This command supports atomic moves within one filesystem. A cross-filesystem move returns a filesystem error and leaves the source in place. Success exits 0, filesystem errors exit 1 and invalid arguments exit 2.

[GNU mv](https://www.gnu.org/software/coreutils/manual/html_node/mv-invocation.html) · [All commands](../../README.md#commands)
