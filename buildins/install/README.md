# install

Install files with chosen permission bits or create a directory tree.

## Install a script

<!-- cli-example -->

```sh
printf 'echo hi\n' > script
cargo run -q -p install -- -D -m 755 script bin/hello
```

The command creates `bin` and installs its executable `hello`. File installations copy the source into a temporary file in the destination directory before replacing the final path. A failed copy leaves an existing destination intact.

Use `-m MODE` for octal or symbolic permissions. The default is `755`. Use `-d` to create directories, `-p` to preserve timestamps, `-t DIR` to select a target directory, or `-T` to use the exact destination path. The command accepts regular source files and follows their symbolic links. Ownership changes, backups and stripping are outside its current scope.

[GNU install](https://www.gnu.org/software/coreutils/manual/html_node/install-invocation.html) · [All commands](../../README.md#commands)
