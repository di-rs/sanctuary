# join

Join sorted inputs on a matching field.

## Join names to build outcomes

<!-- cli-example -->

```sh
work=$(mktemp -d)
printf '1 build\n2 test\n' > "$work/jobs"
printf '1 passed\n2 failed\n' | cargo run -q -p join -- "$work/jobs" -
```

Inputs must be sorted on their join keys using C-locale byte order, or ASCII-folded key order with `-i`. Default fields are separated by runs of spaces and tabs. Use `-t` for one literal separator, `-1`, `-2`, or `-j` for field selection, `-a` for outer joins, `-v` for unmatched lines, and `-z` for NUL records. Duplicate keys produce every matching pair. Both inputs are held in memory. Output field lists and sortedness diagnostics are outside this implementation.

[GNU join reference](https://www.gnu.org/software/coreutils/manual/html_node/join-invocation.html) · [All commands](../../README.md#commands)
