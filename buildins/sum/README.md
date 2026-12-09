# sum

Compute historical BSD and System V checksums.

## Check a byte stream

<!-- cli-example -->

```sh
printf 123456789 | cargo run -q -p sum --
```

The BSD checksum is 53615. The nine bytes occupy one 1024-byte block.
Use `-s` or `--sysv` for the System V algorithm and 512-byte blocks.
With both switches, the last of `-r` and `-s` selects the algorithm.

Each named input produces one line with the checksum, rounded-up block count
and original filename. A dash reads standard input. An unreadable file sets
exit status 1, and processing continues with the remaining operands.

[Command index](../../README.md)
