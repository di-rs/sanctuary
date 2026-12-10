# sha512sum

Compute SHA-512 digests for files or standard input, or verify files against a checksum manifest.

## Hash a byte stream

<!-- cli-example -->

```sh
printf abc | cargo run -q -p sha512sum --
```

The digest is `ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f`. The following two spaces and `-` identify standard input. Pass filenames to hash one or more files, or use `-` explicitly for stdin.

Use `-b` to mark binary records, `-t` for text records, `--tag` for BSD-style records, and `-z` for raw filenames with NUL termination. On Unix both text and binary mode hash the original bytes.

Use `-c MANIFEST` to check files relative to the current directory. Each listed file yields `OK` or `FAILED`. With `-c`, `--quiet` suppresses successes, `--status` suppresses per-file results, and `--ignore-missing` skips missing entries. At least one file must be checked. Use `--strict` to fail on malformed lines and `-w` to identify their line numbers.

Success exits with status 0. Read errors, write errors, and failed verification exit with status 1. Argument errors exit with status 2. Diagnostics and quoting of filenames in verification results are specific to Sanctuary.

[GNU checksum utilities](https://www.gnu.org/software/coreutils/manual/html_node/md5sum-invocation.html) · [All commands](../../README.md#commands)
