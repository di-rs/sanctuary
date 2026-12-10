# xmllint

Check a namespace-free UTF-8 XML 1.0 document or extract a scalar value. A single forward scan tracks the current element path and the string value of the first match.

## Count elements from a file

<!-- cli-example -->

```sh
printf '<report><test/><test/></report>' > report.xml
cargo run -q -p xmllint -- --xpath 'count(/report/test)' report.xml
```

The command prints `2`. Use `-` to read stdin. Pass multiple files to emit one result per file, or use `--noout` to check document structure without printing values.

| Expression | Result |
| --- | --- |
| `count(//item)` | Number of matching items at any depth |
| `boolean(/jobs/*/@id)` | Whether a direct child of jobs has an id attribute |
| `string(//item)` | Text of the first matching element, including text in child elements |
| `string(/jobs/job/@id)` | First matching attribute value, or an empty line |

The supported path grammar covers child steps, a leading descendant search, wildcards and a final named attribute. Predicates, node-set serialization, namespaces, DTDs, external entities, schemas, encodings other than UTF-8 and formatting fall outside this command's interface. The parser reads one input file into memory at a time. Invalid documents return status 1 and unsupported queries return status 10.

[libxml2 xmllint manual](https://gnome.pages.gitlab.gnome.org/libxml2/xmllint.html) · [All commands](../../README.md#commands)
