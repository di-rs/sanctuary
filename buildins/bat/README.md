# bat

Read source files with syntax colors, line numbers and line ranges.

## Read a numbered excerpt from a pipe

<!-- cli-example -->

```sh
printf 'prepare\ncompile\nvalidate\nship\n' | cargo run -q -p bat -- -n -r 2:3
```

The excerpt keeps the original line numbers. Repeat `-r` to combine selections. Use `-r=-3:` for the last three lines, or `-r=10::2` for line ten with two surrounding lines. Negative bounds buffer each input file. Positive ranges stream through the file.

A pipe receives the original bytes by default. Pass `-n` to keep numbering, `-s` to squeeze blank lines or `--tabs=4` to expand tabs. Interactive output uses `less` when available. Use `--paging=never` to write directly to a terminal.

The built-in highlighter recognizes common keywords, strings, numbers and comments in Rust, Python, shell, JavaScript, TypeScript, C, C++ and JSON. Filename extensions select the language, or use `-l rust` for stdin. Color uses a fixed ANSI palette. Upstream themes, custom grammars, Git decorations and configuration files are outside this implementation.

[Command index](../../README.md)
