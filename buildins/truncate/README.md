# truncate

Shrink or extend a file. Shrinking discards bytes beyond the new end. Extending preserves existing bytes and makes the additional region read as zeros.

## Keep the first three bytes

<!-- cli-example -->

```sh
printf abcdef > example
cargo run -q -p truncate -- -s 3 example
```

Afterward, `example` contains the three bytes `abc`.

`-s SIZE` and `--size=SIZE` accept decimal byte counts, binary units such as `K` and `MiB`, and decimal units such as `KB` and `MB`. Prefix the size with `+` to extend, `-` to shrink, `<` to cap, `>` to set a minimum, `/` to round down, or `%` to round up. Quote shell metacharacters, for example `-s '<4K'`. File lengths must fit in a signed 64-bit offset.

`-r FILE` or `--reference=FILE` uses that file's length. An additional relative size adjusts the reference length. `-o` or `--io-blocks` counts the size in each destination's preferred I/O blocks. `-c` or `--no-create` skips missing paths. Symlinks are followed. Files after a failed operand are still attempted.

Success exits 0. File or size errors exit 1. Missing operands and invalid options exit 2. Diagnostic text can differ from GNU.

[GNU truncate](https://www.gnu.org/software/coreutils/manual/html_node/truncate-invocation.html) · [All commands](../../README.md#commands)
