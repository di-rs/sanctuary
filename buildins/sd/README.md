# sd

Replace a regular expression or literal string in a pipeline or a regular file.

## Rename a field

<!-- cli-example -->

```sh
printf 'job=42\njob=77\n' | cargo run -q -p sd -- 'job=([0-9]+)' 'task=$1'
```

The output contains `task=42` and `task=77`. Capture references include numbered groups and named groups such as `${name}`. Use `-F` to treat both operands literally, `-fi` for case-insensitive search or `-fw` to match whole words.

Standard input is processed one line at a time. A final partial line and nonmatching bytes are preserved. Use `-A` to read the entire input and match across line boundaries. The `-n` limit applies per line in streaming mode and per input in across mode.

File operands are edited in place. Each edited file is locked while its original and replacement bytes are held in memory. Symlinks and hard links retain their targets. Pass `-p` to print the proposed contents. Preview emits plain text, including on a terminal. An input or write error returns a failure status.

[Upstream sd](https://github.com/chmln/sd) · [All commands](../../README.md#commands)
