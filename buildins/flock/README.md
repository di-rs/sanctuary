# flock

Acquire a file lock while running a command.

## Run a shell job

<!-- cli-example -->

```sh
cargo run -q -p flock -- guard /usr/bin/printf ready
```

The default exclusive lock waits for its owner to release it. Use `-s` for shared readers, `-n` for immediate failure, `-w SECONDS` for a bounded wait, and `-E CODE` to select a conflict status. Successful acquisition returns the command’s status. Use `FILE -c 'command'` to run a shell string.

With a single numeric operand, flock operates on the shell's already-open descriptor. `-u` unlocks it. Named files are opened without truncation. The command normally inherits the lock descriptor, so its descendants can keep holding the lock. Pass `-o` to close the descriptor in the child, or `-F` to replace flock with the command. Locks use the operating system's advisory file locking.

[util-linux flock manual](https://man7.org/linux/man-pages/man1/flock.1.html) · [All commands](../../README.md#commands)
