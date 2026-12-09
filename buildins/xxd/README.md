# xxd

Inspect bytes in hexadecimal or binary and restore files from their dumps.

## Print hexadecimal

<!-- cli-example -->

```sh
printf Rust | cargo run -q -p xxd -- -p
```

This prints `52757374` and a newline. Without `-p`, each line starts with a byte offset and ends with a printable text column. Input and output default to standard streams. To name both files, pass `xxd input output`.

| Option | Effect |
| --- | --- |
| `-p`, `-ps` | Plain hex, 30 bytes per line by default. Use `-c0` for one line. |
| `-b`, `-e` | Show bits, or reverse each byte group for little-endian display. |
| `-g N`, `-c N`, `-u` | Choose bytes per group, bytes per row and uppercase hex digits. |
| `-a`, `-E` | Collapse long zero runs or display the text column in EBCDIC. |
| `-s N`, `-l N` | Seek to a byte offset and limit the number of input bytes. A negative seek counts from the end of a named file. |
| `-o N`, `-d` | Add a display offset or print offsets in decimal. |
| `-i`, `-n NAME`, `-C` | Emit a C initializer, optionally naming and capitalizing the array. |
| `-r`, `-r -p` | Restore an addressed dump or a plain hex stream. Add `-b` to restore an addressed bit dump. |

In reverse mode, a named output file keeps bytes outside the addressed ranges. It accepts out-of-order patches. Forward gaps on standard output become zero bytes. Reverse mode interprets dump addresses as hexadecimal, including when `-d` is present.

Plain reverse mode accepts hexadecimal pairs and whitespace across line boundaries. For predictable results, give it plain hex instead of annotated or damaged dumps. Formatted dumps support up to 256 columns. Use little-endian display with a column count divisible by its power-of-two group size. The output uses plain text without terminal colors. Successful operations exit 0. I/O failures exit 1 and argument parsing errors exit 2.

[Vim xxd manual](https://vimhelp.org/xxd.txt.html) · [All commands](../../README.md#commands)
