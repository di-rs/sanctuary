# tree

Display a sorted directory tree with depth limits and filename filters.

## Inspect one directory level

<!-- cli-example -->

```sh
mkdir -p demo/src
touch demo/notes
cargo run -q -p tree -- --charset=ascii --noreport -L 1 demo
```

The result lists `notes` and `src` directly beneath `demo`. With no directory
operand, the command scans the current directory.

Use `-a` to include hidden entries, `-d` for directories, `-f` for full paths
or `--dirsfirst` to put directories first. `-I 'target|*.log'` excludes matching
basenames. `-i` removes indentation and `--noreport` omits counts. Branches
follow the locale or an explicit `--charset=ascii` or `--charset=utf-8`.
Symlink targets are displayed without descending into them. The command
supports text output and bytewise filename ordering.

[Command index](../../README.md)
