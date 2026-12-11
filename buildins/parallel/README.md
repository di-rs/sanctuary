# parallel

Run local shell jobs concurrently with grouped output.

## Number a list of files

<!-- cli-example -->

```sh
cargo run -q -p parallel -- -kj2 echo '{#}:{/.}' ::: src/main.rs tests/cli.rs
```

The example prints `1:main` followed by `2:cli`. Each input runs once. Supply literal items after `:::` or pipe one record per line to stdin. Use `-0` for NUL-delimited records, including names containing newlines.

The command template runs under `PARALLEL_SHELL`, `SHELL`, or `/bin/sh`, in that order. Supply a trusted shell template in that shell’s syntax. The replacements `{}`, `{#}`, `{/}`, `{//}`, `{.}`, and `{/.}` insert a shell-quoted item, item number, basename, directory, extensionless path, or extensionless basename.

Use placeholders in argument values and redirection paths. A placeholder can stand alone or appear inside a single- or double-quoted shell argument. For example, `printf '%s\n' "file: {/}"` prints the basename after `file: `, including any spaces or apostrophes in the name. Pass an input as an argument when calling another script.

A template without replacements receives the item at the end. An empty template treats each input as shell code.

Set a positive local worker limit with `-j N`. The default uses the available CPU count. Each job has an empty stdin and temporary files for stdout and stderr. Completed jobs emit both streams as a group. With `-k`, completed jobs wait for earlier jobs before taking more work. A slow first job can leave workers idle in exchange for bounded spool files. The exit status counts failed jobs up to 101. This implementation supports one input source and local execution.

[GNU parallel manual](https://www.gnu.org/software/parallel/parallel.html) · [All commands](../../README.md#commands)
