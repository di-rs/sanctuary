# dc

Evaluate reverse Polish decimal arithmetic from standard input, program files or repeated command-line expressions.

## Print a quotient

<!-- cli-example -->

```sh
cargo run -q -p dc -- -e '3k 1 8 / p'
```

This prints `.125`. Numbers carry an exact decimal coefficient and scale. Division truncates to the precision set by `k`. The `Z` command counts the digits of the integer coefficient. It returns one for zero at any scale and two for `.0012`. The stack supports addition, subtraction, multiplication, division, remainder, integer powers and quotient/remainder pairs. `p` prints the top value; `f` prints the whole stack.

Use `r` to swap the top two values. With fewer than two values on the stack, Sanctuary prints `dc: stack empty` to stderr and exits with status 1. GNU dc 1.4.1 continues silently in this case.

Use `s` and `l` with a register character to save and load values. `S` and `L` push and pop a register's own stack. A bracketed string is a value, and `x` evaluates its instructions. The evaluator supports decimal notation, emits numeric results without line wrapping, and limits scale and absolute exponents to 10,000 and macro nesting to 64. It omits alternative radices, shell commands, array registers, interactive prompting and conditional macros. `q` ends the program.

[GNU dc manual](https://www.gnu.org/software/bc/manual/dc-1.05/html_mono/dc.html) · [All commands](../../README.md#commands)
