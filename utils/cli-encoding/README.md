# CLI encoding

The base32, base64 and basenc commands share file handling, line wrapping and decoding. Power-of-two encodings and Z85 operate on bounded blocks. Base58 converts one whole number and keeps the input in memory. All formats preserve leading zero bytes.

## Process a stream

Use the [base64](../../buildins/base64/README.md) or
[base32](../../buildins/base32/README.md) interface for RFC 4648.
[basenc](../../buildins/basenc/README.md) selects the alphabet explicitly.
