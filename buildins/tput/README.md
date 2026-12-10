# tput

Read a terminal capability from the compiled terminfo database. A boolean
capability sets the exit status, a number prints a decimal line, and a string
writes its bytes to standard output.

## Query the palette

<!-- cli-example -->

```sh
cargo run -q -p tput -- -T xterm-256color colors
```

The result is `256`. Use `tput -T xterm cup 2 5` to encode a cursor position.
The default entry comes from `TERM`. The input database supports the customary
`TERMINFO` and `TERMINFO_DIRS` overrides. With the default terminal, positive
`COLUMNS` and `LINES` environment values override its stored dimensions.
Window-size ioctls, batch mode, and terminal-device initialization are outside
the implemented interface. Database padding directives are omitted on output.

[Terminfo capabilities](https://invisible-island.net/ncurses/man/terminfo.5.html) · [All commands](../../README.md#commands)
