# chmod

Change Unix permission bits on files and directories.

## Make a script executable

<!-- cli-example -->

```sh
work=$(mktemp -d)
touch "$work/script"
cargo run -q -p chmod -- u+x "$work/script"
```

Supply an octal mode or symbolic clauses with `u`, `g`, `o`, or `a`. The command supports class copies such as `g=u`, conditional execute with `X`, and multiple actions. Use `-R` to descend into directories. Symlinks given directly are followed. Nested symlinks are skipped during a recursive walk. Each directory stays open while the command processes its children and applies its final permissions. Recursive changes to the filesystem root are rejected.

[GNU chmod reference](https://www.gnu.org/software/coreutils/manual/html_node/chmod-invocation.html) · [All commands](../../README.md#commands)
