# printf

Write formatted byte strings and integer values.

## Format job identifiers

<!-- cli-example -->

```sh
cargo run -q -p printf -- '%s=%04d\n' build 7 test 19
```

The format repeats until all operands are consumed. Supported directives include `%s`, `%b`, `%c`, `%d`, `%i`, `%u`, `%o`, `%x`, `%X`, and `%%`. For an invalid integer, the command prints the numeric prefix or zero. Overflow prints the nearest representable limit. Both errors report the operand on stderr, continue formatting and exit 1. Use fixed width, fixed precision, numeric prefixes, and sign or alignment flags. Both strings and formats accept documented byte escapes through `%b` or the format itself. Floating-point, shell quoting, and dynamic width directives are outside this implementation.

[GNU printf reference](https://www.gnu.org/software/coreutils/manual/html_node/printf-invocation.html) · [All commands](../../README.md#commands)
