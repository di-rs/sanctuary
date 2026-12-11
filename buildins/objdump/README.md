# objdump

Inspect the architecture, sections, and initialized bytes of an ELF build artifact.

## Inspect a section

<!-- cli-example -->

```sh
cargo run -q -p objdump -- -s -j .data buildins/objdump/tests/inputs/sample.elf
```

The sample’s four initialized data bytes are `11 00 00 00`. Use `-f` to print the ELF target and entry address or `-h` to list section sizes, virtual addresses, and types. Repeat `-j NAME` to select several exact section names. Filters preserve original section order.

The checked output provider is LLVM’s `llvm-objdump`. The supported targets are x86, x86-64, ARM, AArch64, and RISC-V ELF files. Disassembly, archive expansion, symbols and relocation rendering are outside this interface.

[Command index](../../README.md)
