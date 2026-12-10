# cp

Copy regular files and directory trees.

## Copy a binary file

<!-- cli-example -->

```sh
work=$(mktemp -d ./cp-example.XXXXXX)
printf 'source\000data' > "$work/source"
cargo run -q -p cp -- "$work/source" "$work/copy"
```

With two operands, copy the source to the destination. An existing destination directory receives the source under its current name. Supply multiple sources to copy them into one directory. Use `-T` or `--no-target-directory` to treat the destination as a file name. `-n` or `--no-clobber` skips existing files.

File copies follow source symlinks and preserve the mode of an existing destination file. New files use the source's ordinary permission bits filtered by the process umask. Writing through a dangling destination symlink fails. Copies to the same inode fail without truncating it.

Use `-R`, `-r` or `--recursive` for directories. Recursive copies preserve symbolic links, including dangling links. Copying a directory into itself fails before creating the destination. Each source operand is attempted. If two sources would overwrite the same destination, the first one is kept. Status 0 indicates success, 1 indicates a filesystem failure and 2 indicates invalid arguments.

This command supports regular files and recursive trees on Unix. Device nodes, pipes, archive metadata, sparse preservation and interactive prompts are outside its scope.

[GNU cp](https://www.gnu.org/software/coreutils/manual/html_node/cp-invocation.html) · [All commands](../../README.md#commands)
