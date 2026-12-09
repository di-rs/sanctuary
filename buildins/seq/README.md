# seq

Print a sequence of numbers with an optional step and separator.

## Count backward

<!-- cli-example -->

```sh
cargo run -q -p seq -- -s ', ' 5 -2 -1
```

The example prints `5, 3, 1, -1`. With one operand, counting starts at 1. With two operands, they give the start and end. The default step is 1. A step pointing away from the end produces empty output. A nonempty sequence ends with a newline even when `-s` sets another separator.

Signed decimal numbers and powers of ten such as `1e-3` use fixed-point arithmetic. The first number and step determine the displayed decimal places. Use `-w` to pad the integer part with leading zeroes. Values must fit a signed 128-bit integer at their common decimal scale. A zero step or an unrepresentable operand exits with status 1. GNU floating-point format strings and hexadecimal inputs are outside this command’s interface.

[GNU seq](https://www.gnu.org/software/coreutils/manual/html_node/seq-invocation.html) · [All commands](../../README.md#commands)
