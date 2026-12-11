# pkg-config

Read compiler and linker flags, versions and variables from package configuration files.

## Read a module version

<!-- cli-example -->

```sh
cargo run -q --manifest-path buildins/pkg-config/Cargo.toml -- --modversion buildins/pkg-config/tests/inputs/leaf.pc
```

The example prints `1.12.3`. With `PKG_CONFIG_PATH` pointing at the fixture directory, `pkg-config --cflags --libs garden` reads its public dependency `leaf`. Pass `--static` to include private linker flags. `--variable=prefix` prints a module variable.

The Linux compatibility reference is [upstream pkgconf 3.0.11](https://github.com/pkgconf/pkgconf/releases/tag/pkgconf-3.0.11). Repeated public `-Ipath` and `-Lpath` flags keep their first position in search order. Explicit `Libs.private` entries retain their repetitions during static linking.

## Find and check modules

`PKG_CONFIG_PATH` supplies additional directories in order. `PKG_CONFIG_LIBDIR` replaces the built-in search directories. Direct paths ending in `.pc` are also accepted. Variable values expand earlier definitions and `pcfiledir`. Version predicates such as `pkg-config --exists 'leaf >= 1.2'` use the process exit status.

`--exists` succeeds only when each module and its public and private requirements satisfy their version constraints. A failed existence check exits with status 1 and leaves both streams empty. Compiler and linker queries also check private requirements. A successful `--libs` prints public linker flags, and `--static --libs` includes private ones. `--modversion` and `--variable` can read an installed module’s metadata even when one of its dependencies is missing. For failed flag queries, Sanctuary reports the first dependency error in a single `pkg-config:` diagnostic.

This interface handles ASCII module identifiers and UTF-8 metadata, including quoted flags, continuations, and public and private requirements. Sysroot rewriting, cross-compilation personalities, providers, and conflict declarations are outside its scope.

[Command index](../../README.md)
