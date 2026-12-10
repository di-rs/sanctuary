# expr

Evaluate integer, string, and matching expressions.

## Calculate an aligned block count

<!-- cli-example -->

```sh
cargo run -q -p expr -- '(' 1025 + 511 ')' / 512
```

Pass each operator and operand as a separate argument. The evaluator supports arbitrary-precision integer arithmetic, comparisons, short-circuit `|` and `&`, parentheses, anchored basic-regex matching, and the `length`, `substr`, `index`, and `match` functions. String positions count bytes in the C locale. Status 0 indicates a true result, 1 an empty string or numeric zero, and 2 an invalid expression. Group and function nesting is limited to 128.

The `:` operator and `match` select the longest prefix. With a capture group, the result is the text of the first group. Otherwise the result is the number of bytes matched.

[expr manual](https://www.gnu.org/software/coreutils/manual/html_node/expr-invocation.html) · [All commands](../../README.md#commands)
