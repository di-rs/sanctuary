# namei

Trace a pathname through directories and symbolic links.

## Inspect the root directory

<!-- cli-example -->

```sh
cargo run -q -p namei -- /
```

The `f:` line names the path being inspected. The next line identifies `/`
as a directory with `d`. A symbolic link appears as `l name -> target`, followed
by its target’s components at the next level of indentation.

Use `-m` to print symbolic permissions, `-o` to print account and group names,
or `-l` for both with aligned columns. `-n` suppresses expansion of link targets.
An unresolved component sets status 1. The command follows at most 40 links per
operand. Mount-point highlighting and security contexts are outside its scope.

[Command index](../../README.md)
