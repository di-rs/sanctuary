# pr

Paginate single-column text for printing or number a report without headers.

## Number a report

<!-- cli-example -->

```sh
printf 'build\ntest\n' | cargo run -q -p pr -- -t -n
```

The output contains each line number in a five-character field followed by a tab and the original text.

With no operands, `pr` reads stdin. Each file starts a fresh page and line count. Pages default to 66 lines with a date, file name and page number in a 72-character header. The file's modification time supplies the date. Standard input uses the invocation time.

| Option | Effect |
| --- | --- |
| `-l N`, `-w N` | Set page length and heading width. A page of ten lines or fewer omits headings. |
| `-h TEXT`, `-D FORMAT` | Set the heading text and timestamp format. |
| `-t`, `-T` | Omit headers and trailers. Uppercase `-T` removes input form feeds on pages longer than ten lines. Pages of ten lines or fewer retain them. |
| `-f`, `-F` | End formatted pages with form feeds. |
| `-n`, `-N N` | Number lines or choose the first line number. |
| `-o N` | Indent output by N spaces. |

The current implementation handles single-column pages. Multi-column layout, merging files, double spacing, custom number fields and display-width calculations for wide Unicode headings are outside its supported options.

[GNU pr](https://www.gnu.org/software/coreutils/manual/html_node/pr-invocation.html) · [All commands](../../README.md#commands)
