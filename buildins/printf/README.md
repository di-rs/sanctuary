# printf

Write formatted byte strings and integer values.

## Format job identifiers

<!-- cli-example -->

```sh
cargo run -q -p printf -- '%s=%04d\n' build 7 test 19
```

The format repeats until all operands are consumed. Supported directives include `%s`, `%b`, `%c`, `%d`, `%i`, `%u`, `%o`, `%x`, `%X`, and `%%`. For an invalid integer, the command prints the numeric prefix or zero. Overflow prints the nearest representable limit. Both errors report the operand on stderr, continue formatting and exit 1. Use fixed width, fixed precision, numeric prefixes, and sign or alignment flags. Both strings and formats accept documented byte escapes through `%b` or the format itself. Floating-point, shell quoting, and dynamic width directives are outside this implementation.

An integer operand beginning with a single or double quote uses the following character. For example, with `LC_ALL=C.UTF-8`, `printf '%d' "'é"` prints `233`. Locale names with a `UTF-8` or `UTF8` codeset use Unicode code points. Other locale settings and invalid UTF-8 use the first byte. Set `LC_ALL`, `LC_CTYPE`, or `LANG` in descending order of precedence.

Use four hexadecimal digits after `\u` and eight after `\U` in a format or `%b` operand. The active character encoding determines the output bytes. A character that the encoding cannot represent prints as a hexadecimal escape, for example `\u00E9` in the C locale. Formats may begin with a hyphen, as in `printf '-%s\n' item`. An incomplete escape prints the preceding text, reports the error, and exits 1.

[GNU printf reference](https://www.gnu.org/software/coreutils/manual/html_node/printf-invocation.html) · [All commands](../../README.md#commands)
