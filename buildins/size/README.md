# size

Report how an ELF file’s allocated sections contribute to its memory footprint.

## Inspect an object file

<!-- cli-example -->

```sh
cargo run -q -p size -- -B buildins/size/tests/inputs/sample.elf
```

The x86-64 Linux sample has 41 bytes of text, 4 of initialized writable data, and 4 of uninitialized data. The [nm fixture instructions](../nm/README.md#rebuild-the-shared-elf-sample) describe its source and how to rebuild it.

Berkeley output counts read-only allocated sections as text, initialized writable sections as data, and uninitialized storage as BSS. Unallocated sections, including debug metadata, are excluded. Use `-o` or `-x` for octal or hexadecimal sizes, and `-t` to total several files. The default is decimal. This interface accepts individual ELF files. Archive expansion and System V output are outside its scope.

[Command index](../../README.md)
