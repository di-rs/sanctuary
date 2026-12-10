# bc

Evaluate infix decimal arithmetic from program files and stdin. Variables, parentheses, scale and integer powers use the same exact decimal operations as Sanctuary's [dc](../dc/README.md).

## Calculate a rate

<!-- cli-example -->

```sh
printf 'scale=3; total=17; total/8\n' > rate.bc
cargo run -q -p bc -- rate.bc
```

The command prints `2.125`. Statements end at semicolons or newlines. Use `scale` to set division precision, `last` to reuse the preceding output, and `length(n)` or `scale(n)` to inspect a number. Simple variable assignments produce no output.

For fractions smaller than one, `length` counts all decimal places, including leading and trailing zeroes. For example, `length(.0004010)` returns `7`. A standalone `quit` ends evaluation before any expression on its logical line runs. Earlier lines keep their output.

The supported language includes decimal literals, variables, comments, parentheses, unary negation and the binary operators `+`, `-`, `*`, `/`, `%` and `^`. This implementation omits alternate radices, functions defined by a program, conditionals, loops, arrays and the math library. Numeric output uses a single line. Scale and absolute exponents are bounded at 10,000 and expressions support 256 nesting levels. Use it with redirected input for batch evaluation.

[GNU bc manual](https://www.gnu.org/software/bc/manual/html_mono/bc.html) · [All commands](../../README.md#commands)
