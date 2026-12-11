# cli-mounts

Read the calling process’s mount namespace on Linux and mounted volumes on macOS.
The Linux reader handles escaped mount names and optional fields in mountinfo.
On macOS, a path query reads the kernel’s mount source, mount point and type
directly. Each record retains its mount-point path as operating-system bytes.
