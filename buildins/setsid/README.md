# setsid

Run a command in a new session.

## Run a shell job

<!-- cli-example -->

```sh
cargo run -q -p setsid -- -fw /usr/bin/printf ready
```

The command becomes a session leader with a new process group and no controlling terminal. `-c` attaches its standard input as the controlling terminal when permitted. `-f` always creates a child. A process that is already a process-group leader also starts a child. In either case, `-w` waits for the child and returns its status.

When a child is required, Sanctuary starts a fresh copy of the executable, which creates the session and executes the command. Missing commands return 127 and commands that cannot be executed return 126 when the caller waits or no child was needed.

[util-linux setsid manual](https://man7.org/linux/man-pages/man1/setsid.1.html) · [All commands](../../README.md#commands)
