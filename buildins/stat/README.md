# stat

Inspect Unix file metadata or select fields for scripts.

## Print a file’s size

<!-- cli-example -->

```sh
printf abc > sample
cargo run -q -p stat -- -c '%n: %s bytes' sample
```

This prints `sample: 3 bytes`. The default report includes the file type, mode,
ownership, timestamps and storage allocation. A symlink reports its own metadata.
Use `-L` to follow it. Use `-t` for the terse space-separated form.

With `-c FORMAT`, each input produces a line. Use `%n` for the original name,
`%s` for bytes, `%b` and `%B` for allocated blocks and block units, `%o` for
the I/O block size, and `%F` for file type. `%a` and `%A` give permissions in
octal and symbolic notation. `%f` gives the raw mode in hex. `%i` and `%h`
give the inode and hard-link count. `%u`, `%g`, `%U` and `%G` give owner and
group IDs and names. `%d` and `%D` give the device in decimal and hex.

Use `%x`, `%y`, `%z` and `%w` for access, modification, status change and
birth times. Uppercase forms print Unix seconds. An unavailable birth time
prints `-` or `0`. Filesystem reports, field-width modifiers and GNU
shell quoting are outside this implementation.

[Command index](../../README.md)
