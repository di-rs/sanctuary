# iconv

Convert text streams between Unicode and single-byte character encodings.

## Discard characters unavailable in ASCII

<!-- cli-example -->

```sh
printf 'fast☕\n' | cargo run -q -p iconv -- -f UTF-8 -t ASCII -c
```

The output is `fast` followed by a newline. Without `-c`, conversion stops at
the first malformed or unrepresentable character. The command preserves the
successfully converted prefix and reports the byte offset on standard error.
An incomplete final character fails even with `-c`.

Read named files in order or pass `-` for standard input. `-l` lists the
supported encodings. UTF-8, UTF-16LE, UTF-16BE, UTF-32LE, UTF-32BE, ASCII and
ISO-8859-1 are implemented. UTF-16 and UTF-32 require an explicit byte order.
The default encoding comes from the locale. Additional legacy character sets,
transliteration and BOM-based encoding detection are outside the supported scope.

[Command index](../../README.md)
