# du

Summarize allocated disk space and apparent file sizes.

## Count a file’s apparent bytes

<!-- cli-example -->

```sh
printf sanctuary > sample
cargo run -q -p du -- -b sample
```

The result is 9 bytes. By default, the command recursively reports allocated
space in 1024-byte units for each directory. Directory totals include their
children. Symlinks contribute their own storage. Hard links count once across
all operands unless `-l` is supplied.

Use `-sh` for a human-readable total per operand, `-a` for individual files,
`-d N` to limit reporting depth and `-c` for a grand total. `-m` selects
MiB and `-b` selects apparent bytes. `--apparent-size` can accompany
`-h`, `-m` or `-k`. Use `-0` to terminate each record with NUL.
Select output units explicitly in scripts. Block-size environment settings,
symlink traversal and exclusion patterns are outside this implementation.

[Command index](../../README.md)
