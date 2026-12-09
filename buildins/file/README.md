# file

Identify file contents, MIME types and character encodings.

## Inspect JSON from a pipe

<!-- cli-example -->

```sh
printf '{"ready":true}\n' | cargo run -q -p file -- -b --mime-type -
```

The result is `application/json`. Use `-b` for unlabelled output, `--mime-type`
for the media type, `--mime-encoding` for the encoding and `-i` for both.
By default a symbolic link is described directly. `-L` inspects its target.
A FIFO passed by pathname is identified without opening it.

The classifier examines the first 256 KiB. It recognizes common ASCII and UTF-8
text, JSON, shell scripts, PNG, GIF, JPEG, PDF, several archive formats, SQLite,
ELF and WebAssembly. ZIP members, ELF program headers and nested compressed data
are outside its scope. Identification is independent of filename extensions.
The project maintains these rules directly and does not load a libmagic database.

[Command index](../../README.md)
