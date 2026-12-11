# rg

Search code with a regular expression and list files using repository ignore rules.

## Search a text stream

<!-- cli-example -->

```sh
printf 'alpha\nbeta\nalpha two\n' | cargo run -q -p rg -- -n '^alpha'
```

The matching lines are `1:alpha` and `3:alpha two`. Pass a file or directory after the pattern, or use `-` for standard input. Without a path, a pipe or regular-file stdin supplies the input. A terminal or null-device stdin selects the current directory.

Use `-i` for case-insensitive search, `-F` for literal strings, `-e` to supply multiple patterns, and `-v` to select other lines. Use `-l` to list matching files, `-c` to count selected lines per file, or `-q` to check the exit status. `--files`, `--hidden`, `--no-ignore`, and `-g GLOB` control file discovery. Line selection, output formatting and status handling are Sanctuary code. The Rust regex and ignore libraries supply pattern matching and directory traversal.

A match exits 0, an empty result exits 1 and errors exit 2. Directory results are sorted by path. When writing to a regular file, content searches skip that file and its aliases, including an explicit path or redirected standard input. Search is line-oriented and treats a NUL byte as a binary-data boundary. Interactive color, multiline matching, context lines, replacement, PCRE2 and JSON output are outside this release.

[ripgrep](https://github.com/BurntSushi/ripgrep) · [All commands](../../README.md#commands)
