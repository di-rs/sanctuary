# mktemp

Create a private temporary file or directory and print its name.

## Create a working directory

<!-- cli-example -->

```sh
cargo run -q -p mktemp -- -d work.XXXXXX
```

An explicit template is relative to the current directory unless it contains a
path or you supply `-p DIR` or `--tmpdir DIR`. With no template, the command
uses `tmp.XXXXXXXXXX` in the system temporary directory. The final component
must contain at least three consecutive Xs in its last run of Xs. The characters
after that run become the suffix. To use `--suffix TEXT`, end the template with
Xs. Templates and suffixes preserve non-UTF-8 Unix filenames.

Files are created exclusively with permissions at most 0600. `-d` or
`--directory` creates a directory with permissions at most 0700. Creation
failure returns 1. `-q` or `--quiet` suppresses filesystem creation errors. Invalid templates still produce a diagnostic. Success exits
0 and usage errors exit 2. The caller owns cleanup. GNU's dry-run option and
the optional directory value of `--tmpdir` are outside the supported interface.

[GNU mktemp](https://www.gnu.org/software/coreutils/manual/html_node/mktemp-invocation.html) · [All commands](../../README.md#commands)
