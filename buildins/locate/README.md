# locate

Search filename databases without traversing directories.

## Find Rust files in a saved index

<!-- cli-example -->

```sh
printf '\000LOCATE02\000\000/src/lib.rs\000' > paths.db
cargo run -q -p locate -- -d paths.db '*.rs'
```

The example writes a one-record GNU LOCATE02 index and prints `/src/lib.rs`. Pass an existing system index to `-d`, or set `LOCATE_PATH` to a colon-separated list. Matches retain database order. The default is a case-sensitive substring search. A shell wildcard pattern matches the entire path.

Use `-b` to search basenames, `-A` to require every pattern, `-e` to skip deleted paths, and `-l` to limit matches. Use `-0` for filenames containing line breaks and `-c` for a count. A search with zero matches exits with status 1.

The reader supports GNU LOCATE02, mlocate version 0 and BSD bigram databases. A flagged mlocate database restricts listing to directories readable and searchable by the caller. Compressed plocate indexes require a different reader.

[Command index](../../README.md)
