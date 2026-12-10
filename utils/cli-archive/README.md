# CLI archive extraction

Archive commands use an open output directory as their extraction root. Relative member names are traversed through directory descriptors. Regular files are decoded and validated before opening their destination with exclusive creation. While writing members, the extractor restricts newly created directories to their owner. It then restores directory modes from children to parents, verifying the directory’s identity before changing permissions. Existing files are preserved.

[Command index](../../README.md)
