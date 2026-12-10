# cli-utmp

Read active users from native-endian Unix login records. The reader recognizes Darwin’s signed utmpx format and the 384-byte and 400-byte Linux layouts. The host architecture selects the layout when a Linux file length fits both record sizes. The reader emits each user-process record with its original byte fields and timestamp.

[Linux utmp format](https://man7.org/linux/man-pages/man5/utmp.5.html) · [Apple on-disk utmpx layout](https://github.com/apple-oss-distributions/Libc/blob/main/gen/utmpx-darwin.h)
