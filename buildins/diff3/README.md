# diff3

Compare or merge three versions of a text file.

## Merge edits to separate lines

<!-- cli-example -->

```sh
printf 'local\nb\nc\n' > mine
printf 'a\nb\nc\n' > base
printf 'a\nb\nremote\n' > yours
cargo run -q -p diff3 -- -m mine base yours
```

Use `diff3 MINE OLDER YOURS` to report differing regions and line numbers. Add `-m` to write the merge to stdout. A successful merge exits zero. Conflict markers produce status 1 and input errors produce status 2. Supply up to three `-L LABEL` arguments to identify each version in markers. One file may be read from stdin with `-`.

The default merge shows all three versions of a conflict. When both edits agree but differ from the ancestor, GNU's default mode marks the ancestor separately. Use `-m -E` to accept identical edits and show only the competing sides in other conflicts. This implementation handles line-based reports and merges. Ed scripts, binary diffs and external diff programs are outside its supported modes. Highly divergent files can produce larger conflict regions when the shared diff engine reaches its search bound.

[GNU diff3 manual](https://www.gnu.org/software/diffutils/manual/html_node/Invoking-diff3.html) · [All commands](../../README.md#commands)
