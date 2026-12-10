# tac

Write records from each input in reverse order.

## Read a log backwards

<!-- cli-example -->

```sh
printf 'first\nsecond\n' | cargo run -q -p tac --
```

Reverse each input separately. The default separator is newline. Use `-s` to select a literal byte sequence, an empty separator for NUL, or `-b` to attach separators to the following record. The command holds one input in memory and preserves the original bytes, including an unterminated final record. Regular-expression separators are outside this implementation.

[GNU tac reference](https://www.gnu.org/software/coreutils/manual/html_node/tac-invocation.html) · [All commands](../../README.md#commands)
