# uname

Print selected kernel and machine information.

## Run uname

<!-- cli-example -->

```sh
cargo run -q -p uname -- -s
```

The kernel name appears on one line.

## Behavior

`-s`, `-n`, `-r`, `-v` and `-m` select the kernel name, node name, release, version and machine. `-a` selects all five POSIX fields, in that order. GNU processor, hardware platform and OS extensions are outside this interface.

[Command index](../../README.md)
