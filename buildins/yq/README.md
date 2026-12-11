# yq

Query local YAML files or stdin and emit JSON or raw strings. This command implements the filter-and-output interface of Debian's [kislyuk/yq](https://github.com/kislyuk/yq). The YAML reader feeds Sanctuary's own [query engine](../../utils/cli-query/README.md), also used by [jq](../jq/README.md).

## List enabled jobs

<!-- cli-example -->

```sh
printf 'jobs: [{name: build, enabled: true}, {name: test, enabled: false}]\n' > pipeline.yml
cargo run -q -p yq -- -r '.jobs[] | select(.enabled == true) | .name' pipeline.yml
```

This prints `build`. Use `-c` for compact JSON, `-r` for raw scalar strings, `-S` for sorted object keys and `-s` to collect documents. Multiple input files retain their supplied order. YAML aliases and mapping merges are resolved before filtering.

Plain YAML integers retain their decimal value beyond 64 bits. Quoted numerals stay strings. YAML floats round to binary64 before filtering, as in kislyuk/yq 4.4.5 with jq 1.8.2. For example, `9007199254740993` retains its value and `9007199254740993.0` becomes `9007199254740992.0`. Floating-point inputs must be finite. When numeric mapping keys compare equal, the first key supplies the output spelling and the last value wins.

A YAML null key becomes the JSON key `"null"`. An omitted key, `~`, and `!!null` refer to the same YAML key. When a document also has a quoted `"null"` key, yq resolves repeated YAML keys before converting them to JSON strings.

Mapping merges follow the source order used by kislyuk/yq 4.4.5 with PyYAML 6.0.4. Explicit entries override inherited entries. When two donors reuse the same anchored scalar key, the first donor supplies its value. Separately written scalar keys can compare equal after YAML conversion. For example, `~` in the first donor and `null` in the second produce one `"null"` key with the second donor's value.

The accepted filters are the paths, pipelines and built-ins documented for Sanctuary's jq. Input must be representable by JSON. YAML round-tripping, custom tags, alternate output formats and Mike Farah's expression dialect are outside the supported interface.

A filter error preserves results already written and ends evaluation of the current YAML document. yq continues with the next document. A filter error on the final document returns status 5. With `-e`, the last output from a successfully completed document determines the exit status. False and null give status 1, and no output from any completed document gives status 4.

[All commands](../../README.md#commands)
