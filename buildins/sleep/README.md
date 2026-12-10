# sleep

Pause for one or more durations and exit silently.

## Wait for a short interval

<!-- cli-example -->

```sh
cargo run -q -p sleep -- 0.01s
```

The command waits approximately ten milliseconds and produces no output. Each operand is a nonnegative decimal number, optionally followed by s (seconds), m (minutes), h (hours) or d (days). The default unit is seconds. Durations are added before waiting. Scientific notation and `infinity` are accepted. Invalid durations exit 1. The clock resolution and scheduler determine the actual elapsed time. The parser uses a decimal point in every locale. GNU hexadecimal floating-point syntax is outside the supported interface.

[GNU sleep](https://www.gnu.org/software/coreutils/manual/html_node/sleep-invocation.html) · [All commands](../../README.md#commands)
