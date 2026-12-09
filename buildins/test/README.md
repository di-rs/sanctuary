# test

Evaluate a condition and return its truth value as an exit status.

## Compare two integers

<!-- cli-example -->

```sh
cargo run -q -p test -- 17 -gt 4
```

A true expression exits 0 and a false one exits 1. Invalid syntax or an invalid integer exits 2 with a diagnostic. All successful evaluations are silent. Quote shell metacharacters when passing them as operands.

| Expression | Meaning |
| --- | --- |
| `STRING`, `-n STRING`, `-z STRING` | Check whether a string is nonempty or empty |
| `a = b`, `a != b`, `a '<' b`, `a '>' b` | Compare byte strings in C locale order |
| `a -eq b`, `-ne`, `-lt`, `-le`, `-gt`, `-ge` | Compare signed decimal integers, including values larger than 64 bits |
| `-e`, `-f`, `-d`, `-s`, `-L`, `-h`, `-b`, `-c`, `-p`, `-S` | Check existence, type or nonzero file size |
| `file1 -ef file2` | Check whether the paths resolve to the same device and inode |
| `! expression`, `'(' expression ')'` | Negate or group a condition |

Use shell `&&` and `||` for compound conditions. The legacy `-a` and `-o` operators, permission and ownership predicates, file age, and terminal descriptor tests are outside the implemented subset. A single operand such as `--help` is a nonempty string.

[GNU test](https://www.gnu.org/software/coreutils/manual/html_node/test-invocation.html) · [All commands](../../README.md#commands)
