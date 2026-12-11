# CLI compression

The compression commands use this crate for stdin, stdout, file replacement and error handling. Each command provides its own encoder and decoder. File output is written to a temporary file in the destination directory and published only after the codec and flush succeed. When an operation replaces the input, the source is removed after publishing the complete output.

[Command index](../../README.md)
