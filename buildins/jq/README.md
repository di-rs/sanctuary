# jq

Query streams of JSON values with path, selection and pipeline filters.

## Extract names from JSON

<!-- cli-example -->

```sh
printf '{"rows":[{"name":"alpha","ready":true}]}' | cargo run -q -p jq -- -r '.rows[] | select(.ready == true) | .name'
```

The command prints `alpha`. JSON files and standard input can contain multiple
values. `-r` prints bare strings, `-c` produces compact JSON, and `-S` sorts
object keys. The default retains input key order. `-s` combines inputs into an
array; `-R` reads text lines and `-Rs` reads one string including line endings.
`-n` applies the filter once to null.

Queries support object fields, quoted keys, signed array indexes, `.[]`,
optional selectors, pipelines, comma-separated outputs, array collection,
equality, inequality and the `//` fallback. Built-ins include `select`, `map`,
`type`, `length`, `keys`, `keys_unsorted`, `values`, `empty`, `tonumber` and
`tostring`. Use `--arg NAME VALUE` and `--argjson NAME JSON` to bind `$NAME` in a filter. Filters can also use literal JSON values.

Numeric comparisons use jq 1.8.2 decimal semantics. Integer identifiers retain their precision above `2^53`, including when the other operand is a decimal literal. For example, `9007199254740993 == 9007199254740992.0` yields `false`. JSON output preserves significant trailing decimal zeros. The `tonumber` filter also accepts finite decimal strings such as `"+03"`, `".5"` and `"1."`. The non-finite strings `"NaN"` and `"Infinity"` return a conversion error.

With `-e`, false or null as the final output produces status 1 and an empty
result produces status 4. Invalid JSON returns 4, an unsupported filter returns
3, and a runtime filter error returns 5. This implementation does not support
assignments, modules, expression-based object construction or the
full jq language.

[Command index](../../README.md)
