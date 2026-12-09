# yes

Repeat the supplied words as a line until the reader closes its pipe.

## Read three replies

<!-- cli-example -->

```sh
cargo run -q -p yes -- ready | head -n 3
```

The pipeline prints three lines containing `ready`. Without words, each line contains `y`. Multiple operands are joined with one ASCII space. Use `--` before words beginning with a dash. Words retain their original bytes, including embedded newlines.

When the reader closes, the writer terminates with SIGPIPE. Other output errors produce a diagnostic and exit status 1. A bounded reader is necessary when capturing output in a test or benchmark.

[GNU yes](https://www.gnu.org/software/coreutils/manual/html_node/yes-invocation.html) · [All commands](../../README.md#commands)
