# tr

Translate, delete, or squeeze bytes in a stream.

## Normalize an ASCII identifier

<!-- cli-example -->

```sh
printf 'Agent  Run\n' | cargo run -q -p tr -- '[:upper:]' '[:lower:]'
```

Use literal bytes, ascending ranges, backslash escapes, or C-locale character classes in sets. Translate with two sets, delete with `-d`, and squeeze adjacent repeated bytes with `-s`. Combine deletion and squeezing by supplying a second set. Equivalence classes and bracketed repetition expressions are outside this implementation.

[GNU tr reference](https://www.gnu.org/software/coreutils/manual/html_node/tr-invocation.html) · [All commands](../../README.md#commands)
