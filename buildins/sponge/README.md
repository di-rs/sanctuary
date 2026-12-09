# sponge

Read all of standard input before opening the destination. A pipeline can safely read from and write back to the same file.

## Buffer a pipeline

<!-- cli-example -->

```sh
printf 'ready\n' | cargo run -q -p sponge --
```

The example prints `ready` after stdin reaches EOF. Add a path to write to a file, or `-a FILE` to append. With no filename the buffered bytes go to stdout.

Input beyond 1 MiB spills to a temporary file. The destination is opened after the entire input succeeds. Writing through its existing directory entry preserves its ownership, access control, and hard links. The final write is non-atomic and a write failure may leave partial output. Success exits with status 0. An input, temporary-file, or output error exits with status 1.

[moreutils reference](https://joeyh.name/code/moreutils/) · [All commands](../../README.md#commands)
