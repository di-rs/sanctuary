# dd

Copy data between files or standard streams in configurable blocks.

## Read a slice from a stream

<!-- cli-example -->

```sh
printf abcdefgh | cargo run -q -p dd -- bs=2 skip=1 count=2 status=none
```

This writes the four bytes `cdef`. Use `if=PATH` and `of=PATH` for files. `bs` sets both block sizes. `ibs` and `obs` set separate input and output sizes. Size suffixes such as `K`, `MiB` and `MB` and products such as `2x512` are supported.

`count` and `skip` count input records. `iflag=fullblock` joins short reads into complete input blocks. `seek` skips output blocks from the current file position. With inherited stdout, the skip starts after any bytes the caller has already written. By default a successfully opened named output is truncated at the seek position. Add `conv=notrunc` to leave its trailing data intact, or `conv=sync` to pad short input records with zeros.

The default summary includes record counts, bytes and elapsed time. `status=noxfer` prints only record counts and `status=none` suppresses the summary. Invalid operands and I/O errors exit 1. This implementation rejects identical regular input and output files. Character-set conversion, sparse output, byte-count suffixes on record counts, signals and progress reporting are outside its current scope.

[GNU dd](https://www.gnu.org/software/coreutils/manual/html_node/dd-invocation.html) · [All commands](../../README.md#commands)
