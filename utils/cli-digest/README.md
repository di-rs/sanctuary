# CLI digest

The MD5, SHA-1 and SHA-2 commands stream file contents through RustCrypto and share one parser
for GNU checksum records. Each executable supplies its own algorithm and exports
its arguments through the CLI schema. Paths come from command operands in
calculation mode and from the manifest in verification mode.

## Checksum records

A GNU record identifies the digest, text or binary mode, and filename. Names
containing a newline, carriage return, or backslash use GNU escaping. Tagged BSD
records include the algorithm name and can be verified by the matching command.
The NUL-delimited output mode writes the original filename bytes.

Verification resolves names from the caller's working directory. File data is
read in bounded chunks. A manifest is read one line at a time.
