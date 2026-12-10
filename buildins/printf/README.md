# printf

Write formatted byte strings and integer values.

## Format job identifiers

<!-- cli-example -->

```sh
cargo run -q -p printf -- '%s=%04d\n' build 7 test 19
```

The format repeats until all operands are consumed. Supported directives include `%s`, `%b`, `%c`, `%d`, `%i`, `%u`, `%o`, `%x`, `%X`, and `%%`. Signed integer overflow prints the nearest 64-bit limit, reports the operand on stderr, continues formatting and exits 1. Use fixed width, fixed precision, numeric prefixes, and sign or alignment flags. Both strings and formats accept documented byte escapes through `%b` or the format itself. Floating-point, shell quoting, and dynamic width directives are outside this implementation.

[GNU printf reference](https://www.gnu.org/software/coreutils/manual/html_node/printf-invocation.html) · [All commands](../../README.md#commands)
