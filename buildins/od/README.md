# od

Inspect bytes and integer words in files or standard input.

## Show hexadecimal bytes

<!-- cli-example -->

```sh
printf 'A\000Z\n' | cargo run -q -p od -- -An -tx1
```

The example prints `41 00 5a 0a` with a leading space. Each pair represents one input byte. Add `z` to the type, as in `-tx1z`, to show printable ASCII beside the numbers.

| Option | Meaning |
| --- | --- |
| `-A d`, `o`, `x`, or `n` | Select decimal, octal, hexadecimal, or hidden addresses. Octal is the default. |
| `-t TYPE` | Select one display format. Use `x`, `o`, `u`, or `d` for hexadecimal, octal, unsigned decimal, or signed decimal. Append 1, 2, 4, or 8 for the word size in bytes. Integer types without a size use four bytes. |
| `-tc`, `-ta` | Show escaped bytes or seven-bit character names using ASCII. |
| `-b`, `-c`, `-x` | Short forms of `-to1`, `-tc`, and `-tx2`. |
| `--endian=big` or `little` | Select word byte order. The default is native byte order. |
| `-j BYTES`, `-N BYTES` | Skip bytes, then read at most the specified count. Counts accept decimal, leading-zero octal, `0x` for hexadecimal, and byte multiples such as `K`, `KiB`, `KB`, and `b` (512 bytes). |
| `-wN`, `--width=N` | Set the row width in bytes. The default is 16. A bare width option selects 32. The width must be a multiple of the word size. |
| `-v` | Show every row, including duplicates. By default one asterisk replaces consecutive repeated rows. |

Without a type, the output uses two-byte octal words. Offsets count input bytes and include skipped bytes. A partial final word is padded with zero bytes for display. Files form one stream, including when a word crosses a file boundary. Use `-` for stdin, or omit all files. A missing file produces a diagnostic and exit status 1 while subsequent readable inputs are processed.

The command supports one integer or character format per invocation. GNU floating-point types, string extraction and legacy positional offsets are outside its interface.

[GNU od](https://www.gnu.org/software/coreutils/manual/html_node/od-invocation.html) · [All commands](../../README.md#commands)
