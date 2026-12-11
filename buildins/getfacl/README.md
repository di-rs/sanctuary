# getfacl

Inspect POSIX access permissions and Linux default ACLs.

## Inspect access permissions

<!-- cli-example -->

```sh
touch sample
chmod 640 sample
cargo run -q -p getfacl -- -c sample
```

Without options the report includes the file name, owner and group. Use `-n` for numeric identities, `-c` to omit the header, `-a` for the access ACL and `-d` for default entries. Extended and inherited POSIX ACLs are read from the Linux filesystem. On macOS the command reports Unix permission bits. Recursive traversal and Darwin native ACL formats are outside this implementation.

[Command index](../../README.md)
