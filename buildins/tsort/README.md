# tsort

Order dependency pairs topologically.

## Order build steps

<!-- cli-example -->

```sh
printf 'build test\ntest publish\n' | cargo run -q -p tsort --
```

Read ordered pairs of whitespace-delimited byte strings. A pair `a b` puts `a` before `b`. A pair `a a` declares an isolated node. Repeated edges have no additional effect. Ready nodes are emitted in byte order. A cycle or an unpaired token gives an unsuccessful exit status. Other topological sort implementations may select a different valid sequence when several nodes are ready.

[GNU tsort reference](https://www.gnu.org/software/coreutils/manual/html_node/tsort-invocation.html) · [All commands](../../README.md#commands)
