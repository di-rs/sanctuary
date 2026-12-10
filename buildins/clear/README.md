# clear

Write a terminal’s clear-screen sequence and, when present, its extended
scrollback-clearing sequence. Choose an entry with `-T TERM` or set `TERM`.

## Clear a screen

<!-- cli-example -->

```sh
cargo run -q -p clear -- -T xterm -x
```

`-x` preserves scrollback. When the terminal lacks a screen-clearing
capability, the command exits with status 1. Redirecting stdout lets a caller
capture the bytes without changing a terminal.

[ncurses clear](https://invisible-island.net/ncurses/man/clear.1.html) · [All commands](../../README.md#commands)
