# setfacl

Modify POSIX access and default ACLs.

## Give the owning group read access

<!-- cli-example -->

```sh
touch sample
cargo run -q -p setfacl -- -m g::r-- sample
```

Use `-m` to modify entries and `-x` to remove named entries. User and group qualifiers accept numeric IDs and local account names. Linux computes the new effective group permissions from a mask. By default the command updates this mask to include the group class entries. Set the mask explicitly or pass `-n` to keep its existing value. Use `-d` to select directory defaults, `-k` to clear them, or `-b` to restore base access entries and remove defaults. Changes apply to each named path. On Linux filesystems without POSIX ACL support, an owner, group or other entry updates its corresponding mode bits. Named entries and directory defaults require filesystem ACL support. On macOS the command supports the three base Unix access entries. Recursive walks, ACL files, mixed access and default specifications, and conditional execute permissions are outside this implementation.

[Linux manual](https://man7.org/linux/man-pages/man1/setfacl.1.html) · [Command index](../../README.md#commands)
