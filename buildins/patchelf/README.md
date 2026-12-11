# patchelf

Inspect a Linux build artifact’s runtime dependencies and remove embedded search paths.

## List required libraries

<!-- cli-example -->

```sh
cargo run -q -p patchelf -- --print-needed buildins/patchelf/tests/inputs/app.elf
```

The sample lists `libfixture.so.1`. Other queries print the ELF interpreter, shared object name, or runtime search path using `--print-interpreter`, `--print-soname`, and `--print-rpath`. These queries read ELF program segments directly.

## Remove a build-time path

`patchelf --remove-rpath --output clean.elf input.elf` removes both `DT_RUNPATH` and `DT_RPATH` from the dynamic table. Without `--output`, the edit preserves the owner, group, ordinary permission bits, and Linux access ACL. The input stays in place if these permissions cannot be reproduced. The string table and file layout are preserved, so a removed path can still appear in raw file bytes. Existing dependencies keep their order.

Inputs may be 32-bit or 64-bit ELF executables or shared objects. Growing metadata, replacing interpreters, and injecting dependencies are outside this interface.

[Command index](../../README.md)
