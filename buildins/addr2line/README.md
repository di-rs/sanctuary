# addr2line

Map code addresses in a linked ELF executable or shared library to source lines using its DWARF line program.

## Look up an address

<!-- cli-example -->

```sh
cargo run -q --manifest-path buildins/addr2line/Cargo.toml -- -fs -e buildins/addr2line/tests/inputs/sample.elf 1008
```

The sample reports `increment` and `sample.c:2`. Addresses are hexadecimal, with an optional `0x` prefix. With no address arguments the command reads one address per line from stdin. `-a` prints addresses and `-s` uses source basenames.

`-f` reports the enclosing defined ELF function symbol. `-j SECTION` interprets an address as an offset into a named section. Unknown locations print `??:0`. The reader accepts uncompressed DWARF in linked ELF images. Relocatable objects, external debug files, inline stacks, symbol demangling and compressed debug sections are outside this interface.

[Command index](../../README.md)
