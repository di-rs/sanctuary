# rm

Remove files, symlinks, and directory trees.

## Remove a temporary file

<!-- cli-example -->

```sh
work=$(mktemp -d)
touch "$work/old"
cargo run -q -p rm -- "$work/old"
```

Use `-d` to remove empty directories and `-r` to descend into directory trees. `-f` ignores missing paths, `-i` confirms each removal, and `-I` confirms once for recursive removal or more than three operands. `-v` reports removed names. An unsuccessful operand sets the final exit status to 1, and remaining operands are processed.

Directory traversal opens each directory relative to its parent descriptor and checks its identity before removing it. A symlink operand removes the link itself. A trailing slash on a symlink is rejected. The filesystem root and final `.` or `..` components are always protected. Diagnostics and interactive prompt wording are specific to Sanctuary.

[GNU rm reference](https://www.gnu.org/software/coreutils/manual/html_node/rm-invocation.html) · [All commands](../../README.md#commands)
