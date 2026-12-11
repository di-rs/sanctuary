# pgrep

Search Linux processes by executable name or command line and write the matching PIDs.

## Find a process by its exact executable name

<!-- cli-example -->

```sh
mkdir -p snapshot/proc/42
printf '42 (worker) S 1 42 42 0\n' > snapshot/proc/42/stat
export SANCTUARY_SYSROOT=snapshot
cargo run -q -p pgrep -- -x worker
```

This prints `42`. Omit `SANCTUARY_SYSROOT` to read the live Linux process table. The default regular expression searches the kernel's process name. Use `-f` to search the complete command line, `-x` for an exact match, and `-i` for case-insensitive matching. Use `-P` to select children or `-r` to select process states.

`-c` prints the count, `-l` includes the executable name and `-a` includes the arguments. `-n` and `-o` select the newest and oldest matches respectively. Exit status is 0 for a match, 1 for an empty selection and 2 for an invalid pattern or invocation. The regex engine supports byte-oriented alternation, repetition, character classes and anchors. User, terminal and namespace filters are outside its current scope.

[Linux pgrep](https://man7.org/linux/man-pages/man1/pgrep.1.html) · [All commands](../../README.md#commands)
