# Vendored crates

`brush-core/` is [brush-core 0.6.0](https://crates.io/crates/brush-core/0.6.0),
the part of Brush that runs commands, with [brush-core.patch](brush-core.patch)
applied. It also leaves out Brush's tests, examples and package metadata.
`[patch.crates-io]` in the root [Cargo.toml](../Cargo.toml) selects it.

The patch lets Ctrl+C stop what an interactive shell is running. Brush 0.6.0
has no check between commands, so a loop without external programs can't be
stopped, and a list carries on after its current program is interrupted.

To move to a new Brush release, replace `brush-core/` with that release and
apply the patch from this directory:

```sh
patch -d brush-core -p1 < brush-core.patch
```

Keep the `cargo-machete` entry in `brush-core/Cargo.toml`. It covers two
dependencies that Brush declares only to turn on their WebAssembly features.

Remove this directory once a Brush release contains the change.
