# numfmt

Format numeric input with decimal or binary unit suffixes.

## Display byte counts in IEC units

<!-- cli-example -->

```sh
printf '1024\n1536\n' | cargo run -q -p numfmt -- --to=iec-i
```

Read values from operands or the first whitespace-delimited field on each input line. Choose `--to=si`, `iec`, or `iec-i` to scale the output. Use `--from=auto` to read SI and IEC suffixes, `--suffix` to append a label, and `--round` to set the rounding direction. Arithmetic uses checked unsigned 128-bit decimal magnitudes and a separate sign. For example, `--from=auto -10.22` preserves the exact decimal input. Some GNU builds round this value to `-10.23`. Field ranges, locale formatting, and printf-style formats are outside this implementation.

Only the numeric field is decoded as text. Later fields can contain arbitrary bytes. Output uses a space for the first separator between fields and preserves additional separators. Use `-z` for NUL-delimited input and output records.

In SI mode, 1,000 uses the lowercase suffix `k`. The catalog matches GNU coreutils 9.7 on Linux. Coreutils 9.4 prints `K` and rejects lowercase `k` on input.

[GNU numfmt reference](https://www.gnu.org/software/coreutils/manual/html_node/numfmt-invocation.html) · [All commands](../../README.md#commands)
