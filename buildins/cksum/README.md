# cksum

Print the POSIX CRC checksum and byte count of each input.

## Check nine bytes

<!-- cli-example -->

```sh
printf 123456789 | cargo run -q -p cksum --
```

The first two fields are `930766865` and `9` for the nine ASCII digits in
the input. With file operands, the last field is the original path.

With no operands, the command reads standard input and prints two fields.
An explicit `-` reads standard input at that position in the file list.
Unreadable files produce a diagnostic and exit status 1. Later files are
still checked. The command implements the default POSIX CRC algorithm.
The GNU alternate digest algorithms and manifest verification modes are
outside its scope.

[Command index](../../README.md)
