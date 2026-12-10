# csplit

Split an input at line numbers or regular-expression matches.

## Split a log at section headers

<!-- cli-example -->

```sh
work=$(mktemp -d)
printf 'build\n== test ==\npass\n' | cargo run -q -p csplit -- -f "$work/part-" - '/^==/'
```

Specify an absolute line number, `/expression/` to split before a matching line, or `%expression%` to discard the preceding section. Append a signed line offset to a pattern. Repeat the previous instruction with `{N}` or `{*}`. The command reads the input in memory and validates boundaries before opening destination files. Patterns support byte-oriented basic regular expressions, excluding backreferences and GNU-specific escapes. In bracket expressions, single-byte collating symbols such as `[[.a.]]` and equivalence classes such as `[[=a=]]` use byte order. Use `-f` for an output prefix, `-n` for the minimum suffix width, `-z` to omit empty pieces, and `-s` to suppress byte counts.

If an output operation fails, the command removes regular files it created during the run. Pre-existing directory entries are retained, including files and symbolic links already used for output. Their contents may already have changed.

[GNU csplit reference](https://www.gnu.org/software/coreutils/manual/html_node/csplit-invocation.html) · [All commands](../../README.md#commands)
