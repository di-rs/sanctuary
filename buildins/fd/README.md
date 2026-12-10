# fd

Find files, directories and symbolic links while respecting repository ignore rules.

## Find a Rust source file

<!-- cli-example -->

```sh
mkdir -p project
printf 'fn main() {}\n' > project/main.rs
cargo run -q -p fd -- -t f -e rs '^main' project
```

The example prints `project/main.rs`. The pattern is a regular expression, or a glob with `-g`. A lowercase pattern ignores case unless `-s` is set. Use `-i` to ignore case explicitly and `-p` to match the full path.

Put fd-specific exclusions in `.fdignore`. Use `-e` for an extension, `-t` for file, directory or link, `-H` to include hidden entries, `-I` to disable ignore files, `-L` to follow symlinks, and `-d` to set a depth limit. Paths use newline separators, or NUL with `-0`. The ordinary search exits 0 even if it finds nothing. `-q` instead returns 0 for a match and 1 otherwise. Traversal orders siblings by path. Command execution, interactive colors, timestamps and size filters are outside the supported interface. The ignore library handles ignore files and walking. Selection and output are implemented in Sanctuary.

[fd](https://github.com/sharkdp/fd) · [All commands](../../README.md#commands)
