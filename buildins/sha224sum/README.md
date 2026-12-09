# sha224sum

Compute SHA-224 digests for files or standard input, or verify files against a checksum manifest.

## Hash a byte stream

<!-- cli-example -->

```sh
printf abc | cargo run -q -p sha224sum --
```

The digest is `23097d223405d8228642a477bda255b32aadbce4bda0b3f7e36c9da7`. The following two spaces and `-` identify standard input. Pass filenames to hash one or more files, or use `-` explicitly for stdin.

Use `-b` to mark binary records, `-t` for text records, `--tag` for BSD-style records, and `-z` for raw filenames with NUL termination. On Unix both text and binary mode hash the original bytes.

Use `-c MANIFEST` to check files relative to the current directory. Each listed file yields `OK` or `FAILED`. With `-c`, `--quiet` suppresses successes, `--status` suppresses per-file results, and `--ignore-missing` skips missing entries. At least one file must be checked. Use `--strict` to fail on malformed lines and `-w` to identify their line numbers.

Success exits with status 0. Read errors, write errors, and failed verification exit with status 1. Argument errors exit with status 2. Diagnostics and quoting of filenames in verification results are specific to Sanctuary.

[GNU checksum utilities](https://www.gnu.org/software/coreutils/manual/html_node/md5sum-invocation.html) · [All commands](../../README.md#commands)
