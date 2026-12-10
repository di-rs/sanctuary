# nm

Inspect defined and undefined symbols in ELF object files, executables, and shared libraries.

## Show external symbol names

<!-- cli-example -->

```sh
cargo run -q -p nm -- -gj buildins/nm/tests/inputs/sample.elf
```

The sample was compiled from `tests/inputs/fixture.c` for x86-64 Linux. Its global names are `compute`, `external`, and `published`. With the default output, each line contains an address when defined, a type letter, and the symbol name. The address uses the object’s 32-bit or 64-bit width. A common symbol (type `C`) shows its size in this column. The common-symbol test fixture was compiled with `clang -target x86_64-linux-gnu -fcommon -fno-ident -c common.c -o common.elf` from `tests/inputs/`.

Use `-u` for undefined symbols, `--defined-only` for definitions, `-g` for externals, and `-D` for the dynamic table. Sort by name (default) or address (`-n`), reverse the order (`-r`), or retain table order (`-p`). Names are written as raw bytes. This interface accepts individual ELF files. Archive expansion, demangling and GNU version suffixes are outside its scope.

[Command index](../../README.md)
