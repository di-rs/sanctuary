# envsubst

Substitute environment variables in a byte stream.

## Run envsubst

<!-- cli-example -->

```sh
export NAME=Sanctuary
printf 'Hello, $NAME\n' | cargo run -q -p envsubst --
```

The command prints `Hello, Sanctuary`.

## Select variables

`$NAME` and `${NAME}` expand to their environment values, or to an empty string when unset. Names start with an ASCII letter or underscore and may contain digits thereafter. A shell-format operand restricts replacement to names referenced in that operand. `-v FORMAT` lists the names in order, including duplicates, and ignores stdin. Shell quoting, escapes, command substitutions and default-value expressions have no special evaluation. Input and environment values can contain non-UTF-8 bytes.

[Command index](../../README.md)
