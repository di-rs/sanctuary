# objcopy

Extract byte ranges from ELF build artifacts and copy complete ELF files.

## Extract initialized data

<!-- cli-example -->

```sh
cargo run -q -p objcopy -- -O binary -j .data buildins/objcopy/tests/inputs/sample.elf data.bin
```

The sample was compiled for x86-64 Linux. Its initialized integer produces four bytes, `11 00 00 00` in hex. `--dump-section .data=data.bin input.o` copies the same section directly.

## Build a flat image

`objcopy -O binary input.elf image.bin` copies allocated sections with file contents into a flat file ordered by load address. Gaps read as zero. Repeated `-j NAME` arguments select exact sections. Uninitialized storage contributes no bytes. For relocatable objects with overlapping section addresses, select a single section.

Without conversion options, supply input and output paths to copy the complete ELF file. Existing destinations are preserved unless `--force` is supplied. An output must be distinct from the input. Symbol stripping, relocation edits, and formats other than ELF input and binary output are outside this interface.

[Command index](../../README.md)
