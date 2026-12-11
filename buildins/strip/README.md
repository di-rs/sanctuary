# strip

Remove debug data and static symbol metadata from ELF build artifacts.

## Produce a release object

<!-- cli-example -->

```sh
cargo run -q -p strip -- --strip-debug -o release.o buildins/strip/tests/inputs/debug.elf
```

`--strip-debug` retains ordinary defined and undefined symbols and their relocations. `--strip-all` also removes the static symbol table and its relocations. Both modes omit LLVM address-significance metadata when rebuilding symbol indices. The linker then treats addresses conservatively. The program keeps allocated sections and required dynamic symbol metadata.

Supply `-o OUTPUT` to write one result to a separate file. Otherwise each input is replaced after its complete ELF image has been constructed. Inputs must be regular files. In-place edits preserve the owner, group, ordinary permission bits, and Linux access ACL. If these permissions cannot be reproduced, the input stays in place. Archives and non-ELF formats are outside this interface.

[Command index](../../README.md)
