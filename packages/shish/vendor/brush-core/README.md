# Brush core 0.6.0

Shish vendors the published `brush-core` crate, SHA-256
`396ad7b0278bde970da6598d0d2c11eac2516d2b17bae188d1e7ba8ab9a5e886`. Its [history writer](src/history.rs) requests mode
`0600` when creating files on Unix. The [job marker formatter](src/jobs.rs) honors the requested field width in job listings.
The [command search](src/shell/fs.rs) resolves relative `PATH` entries from
the shell's working directory. On `cd`, it drops cached searches that visited a
relative directory, preserving paths pinned with `hash -p`.
The manifest retains `check_elevation` 0.2.7 for Windows under Sanctuary’s
[reviewed license exception](../../../../deny.toml) and identifies the WebAssembly
randomness dependencies for `cargo machete`.
The crate is distributed under the [MIT license](LICENSE).

## Run a shell function

The upstream [embedding example](examples/readme.rs) evaluates a command string
and checks its exit status.

```rust
let mut shell = brush_core::Shell::builder().build().await?;

let result = shell
    .run_string(
        r#"greet() { echo "Hello, $1!"; }; greet world"#,
        &brush_core::SourceInfo::default(),
        &shell.default_exec_params(),
    )
    .await?;

assert!(result.is_success());
```

[Published crate](https://crates.io/crates/brush-core/0.6.0) ·
[Upstream source](https://github.com/reubeno/brush/tree/c10a42388bced8949a905fb784040ca31eb1ae93/brush-core)
