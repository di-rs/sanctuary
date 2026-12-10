# look

Find records beginning with a prefix in a sorted dictionary.

## Find matching words

<!-- cli-example -->

```sh
printf 'apple\napricot\nbanana\n' > words
cargo run -q -p look -- ap words
```

Both `apple` and `apricot` match. Each matching line keeps its original bytes.

The dictionary must be sorted in the same order as the comparison. Without
options, use byte order, as in `LC_ALL=C sort`. Use `-f` to fold ASCII case and
`-d` to compare only ASCII alphanumeric characters. With `-t CHAR`, the prefix
ends at the first occurrence of that character, including the character itself.

Without a file operand the command uses `/usr/share/dict/words` with both
`-f` and `-d`. Some Linux images omit this dictionary. Exit status 0 means
at least one match, 1 means no matches, and 2 indicates a file or usage error.

[Command index](../../README.md)
