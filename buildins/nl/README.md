# nl

Number lines within logical pages.

## Number every line

<!-- cli-example -->

```sh
printf 'build\n\ntest\n' | cargo run -q -p nl -- -b a -w1
```

Choose which lines to number in each header, body, or footer using styles `a`, `t`, and `n`. The default numbers nonempty body lines. Standard page delimiters reset the counter unless `-p` is set. Width, alignment, separator, initial value, increment, and repeated blank line grouping are configurable. Regular-expression styles and custom page delimiters are outside this implementation.

[GNU nl reference](https://www.gnu.org/software/coreutils/manual/html_node/nl-invocation.html) · [All commands](../../README.md#commands)
