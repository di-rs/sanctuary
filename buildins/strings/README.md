# strings

Extract printable ASCII runs and their offsets from raw files.

## Inspect a byte stream

<!-- cli-example -->

```sh
printf 'hi\000toolchain' | cargo run -q -p strings -- -a
```

The output is `toolchain`. The default minimum length is four bytes.
Use `-n N` to change it. Printable ASCII, spaces and horizontal tabs form
runs. The `-w` switch admits the remaining ASCII whitespace as well.

Pass `-t d`, `-t o` or `-t x` to show each run’s starting byte offset in
decimal, octal or hexadecimal. Use `-f` to prefix results with their input
filename. Each file starts at offset zero. With no file operands, input
comes from the pipe or terminal.

The scanner reads each file in full, including with `-a`. Object-section
selection and wide-character encodings are outside its scope.

[Command index](../../README.md)
