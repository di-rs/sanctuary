# ranlib

Build a symbol index so a Linux linker can locate definitions in a static archive.

## Index an archive

<!-- cli-example -->

```sh
cp buildins/ranlib/tests/inputs/library.a library.a
cargo run -q -p ranlib -- -D library.a
```

The sample contains two ELF objects. Its index maps `public_sum` and `exported_integer` to `member.o` and `other` to the second member. Run `nm --print-armap library.a` to inspect it.

The command indexes globally defined and weak ELF symbols in member order. Undefined and local symbols are excluded. Data members, GNU long names, member headers, permissions, and payloads are preserved. An existing index is replaced. `-D` writes a deterministic timestamp (the default) and `-U` uses the current time.

This interface supports normal GNU/System V archives with 32-bit index offsets. Thin, BSD, COFF, and LLVM bitcode archives are outside its scope.

[Command index](../../README.md)
