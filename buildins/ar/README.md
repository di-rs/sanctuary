# ar

Create and inspect Unix data archives used for package members and build artifacts.

## Make a data archive

<!-- cli-example -->

```sh
printf 'ready\n' > status.txt
cargo run -q -p ar -- rc bundle.a status.txt
```

Use `ar t bundle.a` to list names or `ar p bundle.a status.txt` to write the member to stdout. `ar x bundle.a` extracts regular files into the current directory and preserves existing files. Place the destination in an empty directory when extracting all members.

## Update members

`ar r archive.a file` replaces the first member with the same base name or appends it. `q` always appends. `d` removes a selected member. Successful updates replace the archive atomically. The header uses deterministic zero timestamps and ownership fields and retains permission bits. The reader recognizes traditional Unix names, BSD extended names, and GNU long-name tables. Name tables are limited to 16 MiB. Member names are limited to 65,536 bytes when writing.

The command reads data members of indexed libraries. Updating object-library symbol tables, thin archives, and positional insertion are outside its scope.

[Command index](../../README.md)
