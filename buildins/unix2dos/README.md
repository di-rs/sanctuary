# unix2dos

Convert text to DOS line endings.

## Convert standard input

<!-- cli-example -->

```sh
printf 'job=ready\n' | cargo run -q -p unix2dos --
```

In-place conversion preserves the file’s owner, group and Linux access ACL. It retains the existing permission bits and ACL mask. Use `-n INPUT OUTPUT` to write a new file, `-k` to preserve the modification time, and `-q` to suppress progress. The converter skips symbolic links and files containing binary control bytes. It checks controls immediately after a carriage return as well. Upstream 7.4.2 can pass that byte through unchecked. `-f` permits binary bytes. Standard input is converted in blocks, so a pipeline can consume output while its input stays open. Named files are published by renaming a temporary file after conversion succeeds.

`-c mac` selects classic Mac carriage returns. `-l` doubles only the line endings being converted. UTF-8 and UTF-16 byte-order marks are recognized. UTF-16 input with a mark is decoded to UTF-8. The default keeps an existing mark. Use `-b` to preserve a mark, `-r` to remove it, or `-m` to add one. DOS code-page translation and retaining UTF-16 output are outside the supported modes.

[dos2unix manual](https://dos2unix.sourceforge.io/dos2unix/man1/dos2unix.htm) · [All commands](../../README.md#commands)
