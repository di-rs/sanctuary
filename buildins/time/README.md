# time

Measure elapsed time and resource usage of a child command.

## Run a command and save its measurements

<!-- cli-example -->

```sh
cargo run -q --manifest-path buildins/time/Cargo.toml -- -p -o elapsed.txt /usr/bin/printf ready
```

The child's standard input, output and error streams stay connected. The timing report goes to stderr, or to the file supplied with `-o`. `-a` appends to that file. Use `-v` for a labeled report of elapsed and CPU time, peak RSS, page faults, context switches and I/O. The command returns the child's exit status, 126 for commands it cannot execute, or 127 for a missing command.

`-p` prints elapsed, user and system seconds. `-f FORMAT` and the `TIME` environment variable select another format. `%e` and `%E` report elapsed time, `%U` and `%S` report CPU time, `%P` reports CPU utilization, and `%M` reports peak resident memory in KiB. `%C` prints the command and its arguments. `%x` reports its status. Format escapes support newlines, tabs, backslashes and literal percent signs. Resource counters depend on the operating system. Use this executable explicitly in a shell that reserves the word `time`.

[GNU Time manual](https://www.gnu.org/software/time/manual/time.html) · [All commands](../../README.md#commands)
