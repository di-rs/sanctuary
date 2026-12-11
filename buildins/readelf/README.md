# readelf

Inspect ELF headers, string tables, and section contents without loading the file as a program.

## Inspect initialized bytes

<!-- cli-example -->

```sh
cargo run -q -p readelf -- -x .data buildins/readelf/tests/inputs/sample.elf
```

The sample contains the little-endian value 17. Run `readelf -h file` for its class, byte order, target machine, entry address and header counts. Use `readelf -p .strtab file` to list the byte offset of each nonempty string and its printable characters.

Section selectors accept an exact name or a decimal section index and may be repeated. Both ELF classes and byte orders are supported. The checked reference is LLVM’s GNU-style `llvm-readelf` formatter. Architecture-specific flag decoding, extended section numbering, symbol and relocation listings, and DWARF displays are outside this interface.

[Command index](../../README.md)
