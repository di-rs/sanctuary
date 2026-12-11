# setfattr

Set or remove extended attributes on files.

## Attach a user attribute

<!-- cli-example -->

```sh
touch sample
cargo run -q -p setfattr -- -n user.stage -v ready sample
```

Supply a literal, a quoted text value, a hexadecimal value beginning with `0x`, or base64 beginning with `0s`. Without `-v`, the attribute is empty. Use `-x NAME` to remove an attribute. By default the operation follows symbolic links. `-h` operates on a link itself. The filesystem must support the attribute namespace. Bulk restore files are outside this implementation.

[Command index](../../README.md)
