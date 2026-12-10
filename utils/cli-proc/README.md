# cli-proc

Read a live Linux system or a filesystem snapshot. The default root is `/`. Set `SANCTUARY_SYSROOT` to inspect a captured directory containing `proc`, `run` and `etc`. Process enumeration ignores an entry if the process exits before its metadata can be read.
