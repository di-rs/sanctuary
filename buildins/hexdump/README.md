# hexdump

Display binary files as hexadecimal words or canonical hex and ASCII.

## Inspect a byte stream

<!-- cli-example -->

```sh
printf AB | cargo run -q -p hexdump -- -C
```

The hexadecimal bytes `41 42` appear beside the text `AB`. The last line
gives the byte offset immediately after the data. The default display groups
native-endian bytes into 16-bit hexadecimal words. Each full line covers 16 bytes.

Use `-s N` to skip bytes and `-n N` to limit the displayed bytes. Both counts
are decimal. Repeated full rows collapse into a single asterisk unless `-v` is
set. Multiple files form one byte stream. Custom format strings and alternate
numeric bases are outside this implementation.

[Command index](../../README.md)
