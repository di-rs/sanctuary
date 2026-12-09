# CLI archive extraction

Archive commands use an open output directory as their extraction root. Relative member names are traversed through directory descriptors. Regular files are decoded and validated before opening their destination with exclusive creation. Existing files are preserved.

[Command index](../../README.md)
