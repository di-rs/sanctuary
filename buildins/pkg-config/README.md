# pkg-config

Read compiler and linker flags, versions and variables from package configuration files.

## Read a module version

<!-- cli-example -->

```sh
cargo run -q --manifest-path buildins/pkg-config/Cargo.toml -- --modversion buildins/pkg-config/tests/inputs/leaf.pc
```

The example prints `1.12.3`. With `PKG_CONFIG_PATH` pointing at the fixture directory, `pkg-config --cflags --libs garden` reads its public dependency `leaf`. Pass `--static` to include private linker flags. `--variable=prefix` prints a module variable.

Flag output follows pkgconf 2.3.0. Repeated public `-Ipath` and `-Lpath` flags keep their first position in search order. Explicit `Libs.private` entries retain their repetitions during static linking. Debian Bookworm’s pkgconf 1.8.1 adds a space before the final newline of a nonempty flag list. The flag comparisons account for that reference-version difference.

## Find and check modules

`PKG_CONFIG_PATH` supplies additional directories in order. `PKG_CONFIG_LIBDIR` replaces the built-in search directories. Direct paths ending in `.pc` are also accepted. Variable values expand earlier definitions and `pcfiledir`. Version predicates such as `pkg-config --exists 'leaf >= 1.2'` use the process exit status.

This interface handles ASCII module identifiers and UTF-8 metadata, including quoted flags, continuations, and public and private requirements. Sysroot rewriting, cross-compilation personalities, providers, and conflict declarations are outside its scope.

[Command index](../../README.md)
