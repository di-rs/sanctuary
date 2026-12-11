# CLI archive I/O

Archive commands use an open output directory as their extraction root. Relative member names are traversed through directory descriptors. Regular files are decoded and validated before opening their destination with exclusive creation. While writing members, the extractor restricts newly created directories to their owner. It then restores directory modes from children to parents, verifying the directory’s identity before changing permissions. Existing files are preserved.

For named output, the archive commands stage their contents in the destination directory. Publication uses the existing file’s access metadata or, for a new file, the permissions and Linux access ACL assigned by the directory and process umask. The caller must be able to preserve ownership and access on a replacement.

[Command index](../../README.md)
