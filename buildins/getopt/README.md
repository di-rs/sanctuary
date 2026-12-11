# getopt

Normalize short and long options for shell scripts.

## Parse a clustered switch and an output option

<!-- cli-example -->

```sh
cargo run -q -p getopt -- -o av -l output: -- input -av --output='result file'
```

The command writes recognized options, an explicit `--`, and remaining arguments. With the enhanced syntax, argument values use Bourne shell quoting. The legacy first-operand option string enables unquoted output. Short and long options accept a required argument with `:` and an optional attached argument with `::`. Unambiguous long-option prefixes resolve to the full name.

Choose `-s sh`, `bash`, `csh`, or `tcsh` to select quoting. Use `-a` for single-dash long options, `-q` to suppress operand diagnostics, and `-Q` to suppress normalized output. A leading `+` in the short-option specification stops option scanning at the first operand. A leading `-` emits operands in their original positions. Exit status 1 indicates an invalid input option, 2 a malformed parser invocation, and 4 the `-T` capability probe.

[util-linux getopt manual](https://man7.org/linux/man-pages/man1/getopt.1.html) · [All commands](../../README.md#commands)
