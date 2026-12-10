# CLI measurements on macOS and Linux

On December 9–10, 2026 (UTC), an Apple M5 Max ran 143 Sanctuary commands in the first two development-build series. Across 157 paired measurements in those series, Sanctuary had a lower median time in 93. In those two series, the smaller Sanctuary executables were `jq`, `objdump`, `readelf`, `rg`, and `size`. Later sections report the locked-build follow-ups and three Linux tail workloads measured in an emulated ARM64 guest.

## Linux ARM64 tail measurements

An ARM64 Linux 7.0.14-linuxkit guest ran the new `tail` at `f8923cba`, its parent `344b6809`, and Debian GNU coreutils 9.1. The Mac hosted QEMU 11.1.4 with TCG, two virtual CPUs and 768 MiB of RAM. Both Rust releases used the same Cargo profile, static musl target and locally available Rust 1.101 nightly (`db8f076d2`). Absolute timings reflect this emulated guest.

The driver rotated executable order, discarded three warmups per program, and recorded 20 runs per executable per workload. It timed spawning the process and capturing its output with a monotonic clock. Every measured invocation had to exit successfully and match GNU’s bytes. Both tools also produced the same final line with no filename and a regular file redirected to stdin. [Download the 180 Linux samples](measurements/2026-12-10-linux-arm64-tail.csv) · [Fixture and timing method](linux-tail-method.md)

| Workload | Previous Sanctuary (ms) | New Sanctuary (ms) | GNU (ms) | New/previous | New/GNU |
| --- | ---: | ---: | ---: | ---: | ---: |
| file-lines | 73.828 | 11.903 | 13.047 | 0.16× | 0.91× |
| last-lines-stdin | 99.155 | 13.434 | 12.882 | 0.14× | 1.04× |
| last-bytes-file | 12.228 | 9.672 | 11.459 | 0.79× | 0.84× |

The static Rust executable was 1,217,504 bytes, compared with 1,219,816 bytes for its parent and 134,216 bytes for the distro executable. The CSV records the SHA-256 digests for all three executables and both input files. The macOS series below uses Hyperfine and a separate capture method.

## Text filters, terminal and session commands

Each macOS ARM64 comparison used a release binary, three warmups and 20 timed observations per executable for each workload, or 25 for `zipinfo` and `lz4`. The table gives median wall time, including process startup. Size counts the executable or script on disk. For `ts`, the reference size covers the Perl script alone. For `clear` and `tput`, both tools use separately installed terminal data. [Download all 800 timings, byte sizes and executable hashes](measurements/2026-12-10-text-and-system-workloads.csv)

| Command | Workload | Reference | Sanctuary (ms) | Reference (ms) | Ratio | Sanctuary bytes | Reference bytes |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| `awk` | select-first-field | macOS awk | 23.636 | 121.813 | 0.19× | 2,238,992 | 465,408 |
| `clear` | vt100-screen | ncurses | 1.467 | 1.381 | 1.06× | 895,104 | 51,440 |
| `diffstat` | summarize-patch | macOS diffstat | 2.984 | 3.584 | 0.83× | 860,736 | 267,392 |
| `flock` | run-under-lock | util-linux | 2.392 | 2.979 | 0.80× | 1,174,144 | 52,296 |
| `lz4` | compress-records | LZ4 | 6.501 | 5.647 | 1.15× | 879,824 | 285,824 |
| `lz4` | decode-records | LZ4 | 5.481 | 6.387 | 0.86× | 879,824 | 285,824 |
| `lzip` | compress-records | lzip 1.22 | 48.093 | 38.813 | 1.24× | 1,313,984 | 133,912 |
| `lzip` | decode-records | lzip 1.22 | 15.709 | 15.777 | 1.00× | 1,313,984 | 133,912 |
| `mlr` | count-events | Miller v5.10.2 | 11.682 | 12.501 | 0.93× | 911,712 | 911,728 |
| `patch` | apply-middle-hunk | macOS patch | 2.749 | 17.881 | 0.15× | 1,139,504 | 351,072 |
| `pr` | paginate-report | GNU coreutils | 12.930 | 35.600 | 0.36× | 946,192 | 133,312 |
| `rsync` | local-transfer | macOS rsync | 5.893 | 32.607 | 0.18× | 1,845,776 | 1,342,352 |
| `sd` | replace-words | upstream sd v1.1.0 | 19.769 | 68.341 | 0.29× | 2,222,432 | 1,942,880 |
| `setsid` | start-session | util-linux | 2.254 | 1.977 | 1.14× | 1,096,000 | 34,984 |
| `tput` | cursor-position | ncurses | 1.478 | 1.662 | 0.89× | 928,704 | 53,344 |
| `ts` | timestamp-events | moreutils (Perl) | 30.256 | 5348.733 | 0.01× | 912,304 | 4,679 |
| `users` | list-active-logins | GNU coreutils | 2.210 | 318.640 | 0.01× | 811,088 | 93,576 |
| `who` | list-active-logins | GNU coreutils | 2.814 | 351.181 | 0.01× | 895,648 | 112,528 |
| `zipinfo` | list-members | Info-ZIP | 1.778 | 3.490 | 0.51× | 844,896 | 682,928 |


## Source revisions

The measured binaries came from development checkouts based on `9129ca6a`, including command renames and implementations in progress. Each sample file identifies the actual executables by SHA-256. The documentation and implementation PRs can be reviewed independently. The measured command names reflect the development builds.

- [Independent reference harness](https://github.com/di-rs/sanctuary/pull/461)
- [Filesystem and pipeline commands](https://github.com/di-rs/sanctuary/pull/463)
- [Host and stream utilities](https://github.com/di-rs/sanctuary/pull/464)
- [Hostname and user identification](https://github.com/di-rs/sanctuary/pull/467)
- [Text and number utilities](https://github.com/di-rs/sanctuary/pull/468)
- [Binary encodings and checksums](https://github.com/di-rs/sanctuary/pull/470)
- [Text and process utilities](https://github.com/di-rs/sanctuary/pull/471)
- [Streaming split implementation](https://github.com/di-rs/sanctuary/pull/472)
- [Conventional executable names](https://github.com/di-rs/sanctuary/pull/474)
- [Strings and historical checksums](https://github.com/di-rs/sanctuary/pull/475)
- [Diff, hexdump, look, printf and timeout](https://github.com/di-rs/sanctuary/pull/477)
- [Buffered comm implementation](https://github.com/di-rs/sanctuary/pull/478)
- [Integrated 84-command workspace](https://github.com/di-rs/sanctuary/pull/479)
- [Release-profile experiment on ten unchanged programs](https://github.com/di-rs/sanctuary/pull/482)
- [Disk usage, metadata and compression](https://github.com/di-rs/sanctuary/pull/483)
- [File modes, named pipes and path validation](https://github.com/di-rs/sanctuary/pull/484)

## Compact release on 98 commands

The 98-command workspace at commit `c70107a0` enabled thin LTO and stripped symbols in Cargo’s release profile. A locked offline release build produced all 98 executables. Hyperfine 2.0.0 measured 116 workloads from 95 suites on the arm64 Mac with three warmups and ten timed runs per executable. The Linux programs `namei` and `mountpoint` lacked host references. This revision had no package-owned suite for the unbounded output of `yes`.

Of 109 paired workloads, 64 had a Sanctuary median at or below the reference. 80 were within 1.2× the reference time or faster. The median Sanctuary/reference time ratio was 0.911×. The largest time ratios were `tail` last-lines-stdin (5.37×), `tail` file-lines (4.85×), `head` byte-prefix-stdin (3.64×). Among 91 commands with comparable binaries, only `rg` was smaller (0.419× upstream ripgrep). The median executable size ratio was 7.85×. File sizes include every architecture slice in the reference executable.

The CSV contains all 2,250 wall-clock samples and SHA-256 digests for the executables, suite definitions and any fixture generator. Each suite was checked against the immutable source revision. This sweep uses a different source revision from the development builds. The separate ten-program profile experiment measures the effect of changing only the Cargo release settings. [Download the compact workspace sweep](measurements/2026-12-09-compact-workspace.csv) · [Download the profile experiment samples](measurements/2026-12-09-release-profile.csv)

A follow-up alternated the default and compact builds of `true` over 20 paired rounds. The compact build ran first in half the rounds. The CSV includes each startup time, the clean build time and the executable size for both profiles. [Download the ordered `true` samples](measurements/2026-12-10-true-profile-order.csv) · [Build settings and timing method](cli-release-builds.md)

At `29838e76`, the playground’s `cli-dist` builds of ten commands were 29–34% smaller than their stripped release builds. The CSV records each executable’s size and SHA-256 digest alongside 20 timings per workload and profile. [Download the distribution profile measurements](measurements/2026-12-10-cli-distribution-profile.csv)

## File copy, installation, discovery and removal

A second locked compact release at commit `a3c4fc2f` measured four commands on the same Mac, with three warmups and ten samples for each executable. The references were GNU coreutils 9.12 for `dd`, `install` and `rm` and fd 10.5.2. [Download the four paired workloads](measurements/2026-12-09-copy-install-discovery.csv)

| Command | Workload | Sanctuary (ms) | Reference (ms) | Ratio | Sanctuary bytes | Reference bytes |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `dd` | copy-64k-records | 2.380 | 2.680 | 0.89× | 845,216 | 132,640 |
| `fd` | filtered-tree | 3.769 | 8.322 | 0.45× | 2,578,160 | 3,020,288 |
| `install` | install-file | 5.125 | 2.697 | 1.90× | 862,640 | 180,152 |
| `rm` | remove-tree | 15.502 | 15.456 | 1.00× | 828,352 | 132,192 |

## Archive creation on the compact release

Commit `3d31faeb` added two archive writers. The package suites checked that the system tools could unpack the created files byte for byte. Each executable ran ten times after three warmups on the same Mac. Both references came from `/usr/bin`. [Download the archive workloads](measurements/2026-12-09-archive-creation.csv)

| Command | Workload | Sanctuary (ms) | Reference (ms) | Ratio | Sanctuary bytes | Reference bytes |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `cpio` | create-archive | 4.456 | 14.811 | 0.30× | 913,408 | 314,608 |
| `tar` | create-archive | 3.352 | 3.845 | 0.87× | 1,080,880 | 421,904 |

## Inspection and formatting on the compact release

Commit `ed067d14` supplied six additional compact binaries with host references. Their package suites used ten timed runs after three warmups per executable. They used Apple system tools for `column`, `file` and `jq`, GNU coreutils for `fmt` and `expr`, and upstream Tree 2.2.1. The host had no matching `findmnt` reference. [Download the inspection and formatting workloads](measurements/2026-12-10-inspection-workloads.csv)

| Command | Workload | Sanctuary (ms) | Reference (ms) | Ratio | Sanctuary bytes | Reference bytes |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `column` | align-table | 7.511 | 16.213 | 0.46× | 861,376 | 216,896 |
| `expr` | calculate-block-count | 1.595 | 2.143 | 0.74× | 2,255,728 | 168,528 |
| `file` | json-content | 1.311 | 1.012 | 1.29× | 877,792 | 713,808 |
| `fmt` | normalize-paragraphs | 12.285 | 7.746 | 1.59× | 827,888 | 111,136 |
| `jq` | filter-records | 1.292 | 1.570 | 0.82× | 1,028,672 | 2,225,280 |
| `tree` | small-checkout | 3.800 | 3.306 | 1.15× | 2,306,848 | 111,544 |

## Ownership, archive members and option parsing

Four compact binaries at commit `9dc2f354` ran against GNU coreutils 9.12, Apple ar and enhanced getopt 1.1.6. Each comparison used three warmups and ten timed runs per executable. [Download the ownership, archive and option workloads](measurements/2026-12-10-owner-and-archive-workloads.csv)

| Command | Workload | Sanctuary (ms) | Reference (ms) | Ratio | Sanctuary bytes | Reference bytes |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `ar` | print-member | 4.711 | 11.587 | 0.41× | 879,696 | 200,560 |
| `chgrp` | set-tree-ownership | 7.157 | 8.700 | 0.82× | 846,816 | 131,704 |
| `chown` | set-tree-ownership | 8.165 | 8.452 | 0.97× | 846,816 | 131,704 |
| `getopt` | normalize-options | 2.962 | 3.229 | 0.92× | 844,352 | 52,120 |

## Further compact release builds

The following workloads used locked offline builds, three warmups and ten timed samples per executable. Each row identifies the source revision. The CSV includes the lockfile, suite, generator and binary hashes alongside independently measured file sizes and raw timings. [Download the 240 samples](measurements/2026-12-10-locked-additions.csv)

| Revision | Command | Workload | Reference | Sanctuary (ms) | Reference (ms) | Ratio |
| --- | --- | --- | --- | ---: | ---: | ---: |
| `33cc1f40` | `b2sum` | digest-file | GNU coreutils | 8.060 | 7.383 | 1.09× |
| `33cc1f40` | `nm` | inspect-object | macOS | 1.690 | 6.573 | 0.26× |
| `33cc1f40` | `size` | inspect-object | LLVM | 1.409 | 1.331 | 1.06× |
| `6c16a8a7` | `dos2unix` | convert-line-endings | dos2unix 7.4.2 | 3.881 | 53.073 | 0.07× |
| `6c16a8a7` | `iconv` | utf8-to-ascii | macOS | 4.021 | 102.307 | 0.04× |
| `6c16a8a7` | `unix2dos` | convert-line-endings | dos2unix 7.4.2 | 4.105 | 50.067 | 0.08× |
| `23b9233e` | `patch` | apply-middle-hunk | macOS | 2.623 | 19.957 | 0.13× |
| `23b9233e` | `pkg-config` | expand-package-flags | pkgconf 2.3.0 | 1.293 | 1.401 | 0.92× |
| `ab705e64` | `diff3` | merge-independent-edits | macOS | 5.199 | 22.302 | 0.23× |
| `ab705e64` | `objcopy` | extract-section | LLVM | 2.311 | 10.106 | 0.23× |
| `ab705e64` | `objdump` | dump-data | LLVM | 1.730 | 1.717 | 1.01× |
| `ab705e64` | `readelf` | dump-symbol-names | LLVM | 1.680 | 10.176 | 0.17× |

## Locked workspace repeat

The integrated Rust workspace at commit `ab167349` was built with `cargo build --release --locked --offline --workspace --bins`. That revision pins the November 20 Rust nightly. Its Cargo.lock SHA-256 was `5a484f6cbe6cba3a563348b83f715d0139dd57ff35d3ee9f3eaf4d28e9f0ae8f`.

One release build ran 104 workloads across 83 package-owned suites on the same arm64 Mac. Each workload took ten samples per executable after three warmups. Of 97 paired workloads, Sanctuary had a lower median time in 60. The median candidate/reference time ratio across paired workloads was 0.948×. Each of the 79 commands with an independent reference produced a larger executable. The CSV includes every wall-clock sample, executable byte count and executable hash. Its measurements are separate from the development-build totals above. [Download the locked workspace sweep](measurements/2026-12-09-locked-workspace.csv)

## First 27 commands

- The host ran macOS 27.2.1 (26B131) on arm64. Hyperfine 2.0.0 took 20 wall-clock samples per command after three warm-ups. It ran the release binaries directly with output piped, locale `C`, timezone UTC and logging disabled. The harness checked output, exit status and declared file effects before timing. Each workload includes process startup.
- The working tree contained the command renames, raw-byte fixes and new builtins on top of Sanctuary commit `9129ca6a`. The build used Cargo’s release profile and default features. The pinned December compiler and several dependency archives were unavailable locally. The measured build used the November 20 Rust nightly (1.102.0-nightly, 6905905bb), LLVM 23.1.6 and cached crates, including `clap 4.6.9`, `flexi_logger 0.31.10`, `serde 1.0.229`, `regex 1.13.1` and `sha2 0.11.1`. [Base revision](https://github.com/di-rs/sanctuary/commit/9129ca6a7f269133ad8b8c9d9c9900f0cd463e88)
- macOS references were the system executables in `/bin` or `/usr/bin`. GNU references came from Homebrew coreutils 9.12. The first calendar, listing and word-count workloads ran without a reference. Calendar arguments, directory ordering, count widths and character handling vary by implementation. The Apple follow-up below compares the operations that produced identical output.
- The CSV contains each measured executable’s SHA-256, byte length and all 20 wall-clock samples in nanoseconds. Ratios divide the Sanctuary median by the paired reference median. A value below 1 means the Sanctuary median was faster in this run. Submillisecond differences are sensitive to scheduling. [Download the samples](measurements/2026-12-09-macos-arm64.csv)

The version inventory records the complete workspace resolution for the exploratory
build and the repository lock at measurement time. Individual executables link
their own dependency subsets. The offline build used the published RustCrypto
0.11.0 tag sources for the MD5 and SHA-1 crates.
[Resolved crate versions](measurements/2026-12-09-dependency-versions.csv)

### Workload timings

| Command | Workload | Reference | Sanctuary (ms) | Reference (ms) | Ratio |
| --- | --- | --- | ---: | ---: | ---: |
| `basename` | multiple-names | GNU | 1.314 | 1.228 | 1.07× |
| `basename` | multiple-names | macOS | 1.248 | 0.741 | 1.68× |
| `basename` | strip-suffix | GNU | 1.344 | 1.353 | 0.99× |
| `basename` | strip-suffix | macOS | 1.268 | 0.826 | 1.53× |
| `cal` | leap-month | None | 2.397 | — | — |
| `cal` | whole-year | None | 2.018 | — | — |
| `cat` | copy-text | macOS | 4.833 | 2.898 | 1.67× |
| `cat` | number-and-squeeze | macOS | 8.367 | 41.976 | 0.20× |
| `comm` | all-columns | macOS | 52.368 | 14.056 | 3.73× |
| `comm` | shared-only | macOS | 29.121 | 10.803 | 2.70× |
| `cut` | select-bytes | macOS | 20.226 | 173.072 | 0.12× |
| `cut` | select-fields | macOS | 24.001 | 76.141 | 0.32× |
| `dirname` | multiple-parents | GNU | 1.296 | 1.222 | 1.06× |
| `dirname` | multiple-parents | macOS | 1.316 | 0.744 | 1.77× |
| `dirname` | parent | GNU | 1.375 | 1.347 | 1.02× |
| `dirname` | parent | macOS | 1.382 | 0.755 | 1.83× |
| `echo` | print-arguments | macOS | 2.359 | 0.840 | 2.81× |
| `echo` | without-newline | macOS | 2.423 | 0.855 | 2.83× |
| `false` | failure | macOS | 2.055 | 0.913 | 2.25× |
| `find` | filtered-tree | macOS | 4.597 | 4.963 | 0.93× |
| `grep` | count-alternation | macOS | 5.488 | 16.678 | 0.33× |
| `grep` | matching-lines | macOS | 5.884 | 10.008 | 0.59× |
| `head` | byte-prefix-stdin | macOS | 2.594 | 1.065 | 2.44× |
| `head` | line-prefix | macOS | 4.459 | 4.840 | 0.92× |
| `link` | create-hard-link | GNU | 1.604 | 1.517 | 1.06× |
| `link` | create-hard-link | macOS | 1.610 | 1.065 | 1.51× |
| `ls` | directory-entries | None | 2.674 | — | — |
| `ls` | long-directory-listing | None | 40.847 | — | — |
| `md5sum` | digest-file | GNU | 11.202 | 11.259 | 0.99× |
| `mkdir` | nested-parents | macOS | 2.510 | 1.129 | 2.22× |
| `mkdir` | sibling-directories | macOS | 2.548 | 1.076 | 2.37× |
| `pwd` | physical-path | macOS | 2.237 | 1.210 | 1.85× |
| `sha1sum` | digest-file | GNU | 4.426 | 5.408 | 0.82× |
| `sha224sum` | digest-file | GNU | 4.223 | 5.031 | 0.84× |
| `sha256sum` | digest-file | GNU | 4.276 | 5.042 | 0.85× |
| `sha384sum` | digest-file | GNU | 6.233 | 7.292 | 0.85× |
| `sha512sum` | digest-file | GNU | 6.036 | 6.879 | 0.88× |
| `tail` | file-lines | macOS | 7.603 | 1.402 | 5.42× |
| `tail` | last-bytes-file | macOS | 2.057 | 2.517 | 0.82× |
| `tail` | last-lines-stdin | macOS | 7.956 | 0.866 | 9.19× |
| `touch` | create-files | macOS | 2.741 | 1.083 | 2.53× |
| `touch` | set-modification-time | macOS | 2.340 | 0.934 | 2.51× |
| `true` | success | macOS | 2.129 | 1.102 | 1.93× |
| `uniq` | collapse-runs | macOS | 10.646 | 13.605 | 0.78× |
| `uniq` | retain-distinct-lines | macOS | 11.408 | 14.602 | 0.78× |
| `unlink` | remove-entry | GNU | 1.416 | 1.305 | 1.09× |
| `unlink` | remove-entry | macOS | 1.485 | 0.954 | 1.56× |
| `wc` | all-counts | None | 16.362 | — | — |
| `wc` | unicode-characters | None | 4.791 | — | — |

The Sanctuary median was lower in 17 of 43 paired measurements. The table includes 6 candidate-only measurements. The `tail last-lines-stdin` workload uses a regular file redirected to stdin. Sanctuary reads that descriptor as a stream. A pipe needs a separate workload.

### Executable sizes

These are on-disk executable bytes. Apple ships universal system binaries containing several architectures. The arm64e column reports one slice from `lipo -detailed_info`. Sanctuary and the GNU reference binaries each contain a single arm64 slice. Shared libraries and sandbox images are outside these byte counts. A dash means that implementation was outside the measured comparisons.

| Command | Sanctuary bytes | macOS file bytes | macOS arm64e bytes | GNU file bytes |
| --- | ---: | ---: | ---: | ---: |
| `basename` | 1,052,768 | 166,912 | 52,224 | 93,544 |
| `cal` | 1,848,960 | — | — | — |
| `cat` | 1,848,256 | 184,336 | 53,264 | — |
| `comm` | 1,865,184 | 167,008 | 52,320 | — |
| `cut` | 1,930,496 | 167,824 | 53,136 | — |
| `dirname` | 1,052,128 | 166,512 | 51,824 | 93,512 |
| `echo` | 1,800,688 | 166,480 | 51,792 | — |
| `false` | 1,466,032 | 133,184 | 34,880 | — |
| `find` | 3,612,736 | 269,168 | 88,944 | — |
| `grep` | 4,012,080 | 251,680 | 87,840 | — |
| `head` | 1,851,808 | 167,296 | 52,608 | — |
| `link` | 1,033,280 | 167,536 | 52,848 | 93,080 |
| `ls` | 1,880,192 | — | — | — |
| `md5sum` | 1,140,352 | — | — | 111,504 |
| `mkdir` | 2,249,136 | 166,816 | 52,128 | — |
| `pwd` | 2,249,424 | 166,560 | 51,872 | — |
| `sha1sum` | 1,140,816 | — | — | 111,536 |
| `sha224sum` | 1,141,216 | — | — | 111,712 |
| `sha256sum` | 1,141,360 | — | — | 111,712 |
| `sha384sum` | 1,141,216 | — | — | 111,712 |
| `sha512sum` | 1,141,376 | — | — | 111,712 |
| `tail` | 1,847,040 | 184,688 | 53,616 | — |
| `touch` | 2,275,808 | 167,136 | 52,448 | — |
| `true` | 1,466,032 | 133,184 | 34,880 | — |
| `uniq` | 1,827,584 | 167,504 | 52,816 | — |
| `unlink` | 1,035,280 | 184,544 | 53,472 | 93,048 |
| `wc` | 1,845,184 | — | — | — |

## Additional commands

The second series used the same host, Hyperfine version and November Rust nightly. The release executables came from local builds with cached dependencies. The package suites used three or five warmups and 20, 30 or 35 measured runs per executable. The CSV records the exact count, executable hash, suite hash and input generator hash where applicable. [Download the additional samples](measurements/2026-12-09-macos-arm64-additional.csv)

GNU refers to Homebrew coreutils 9.12. GNU gettext identifies the gettext-runtime 1.0 `envsubst` reference. Zstandard refers to Homebrew zstd 1.6.0. Other independent references include XZ Utils 5.8.5, ripgrep 16.0.0, fd 10.5.2 and Tree 2.2.1. The enhanced getopt 1.1.6 reference used the upstream source with its bundled GNU option parser. The dos2unix 7.4.2 project supplied independently compiled references for both line-ending conversions. The bzip2 and xz builds used published dependency source tags from a local cache. The ZIP commands used the source of rawzip 0.5.3 verified against its upstream release. The `sponge` reference was a local build of moreutils. `mktemp` creates a random filename and its suite checks the resulting file. Commands that rely on Linux login, mount and hardware databases have candidate-only macOS rows where a native reference was unavailable. Login record timings use a generated database of 4,096 synthetic sessions. The reference for `setsid` came from util-linux 2.40.4, `flock` from discoteq/flock 0.4.0, `patchelf` from NixOS/patchelf 0.18.0 and `lspci` from pciutils 3.14.0. The size columns count whole executable files, including all slices in macOS system binaries. Each timing includes process startup.

| Command | Workload | Reference | Runs | Sanctuary (ms) | Reference (ms) | Ratio | Sanctuary bytes | Reference bytes |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `ar` | print-member | macOS | 20 | 2.636 | 4.802 | 0.55× | 1,157,792 | 200,560 |
| `arch` | machine | macOS | 20 | 1.369 | 0.777 | 1.76× | 1,011,312 | 166,800 |
| `awk` | select-first-field | macOS | 20 | 23.636 | 121.813 | 0.19× | 2,238,992 | 465,408 |
| `b2sum` | digest-file | GNU | 20 | 11.912 | 13.385 | 0.89× | 1,201,792 | 112,216 |
| `base32` | encode-file | GNU | 35 | 6.145 | 11.149 | 0.55× | 1,232,688 | 110,552 |
| `base64` | encode-file | GNU | 35 | 5.667 | 9.151 | 0.62× | 1,232,688 | 110,488 |
| `basenc` | encode-file | GNU | 35 | 5.699 | 12.194 | 0.47× | 1,268,688 | 115,360 |
| `bzip2` | compress-file | macOS | 20 | 150.981 | 158.967 | 0.95× | 1,261,440 | 267,216 |
| `chmod` | set-file-modes | GNU | 20 | 3.863 | 3.775 | 1.02× | 1,098,784 | 114,488 |
| `cksum` | file | macOS | 20 | 17.752 | 14.386 | 1.23× | 1,080,960 | 199,840 |
| `cmp` | equal-files | macOS | 35 | 6.258 | 15.513 | 0.40× | 1,122,128 | 167,648 |
| `column` | align-table | macOS | 20 | 8.093 | 15.802 | 0.51× | 1,118,768 | 216,896 |
| `cp` | copy-one-mib | GNU | 20 | 1.886 | 1.458 | 1.29× | 1,120,960 | 177,216 |
| `cpio` | create-archive | macOS | 20 | 3.438 | 13.710 | 0.25× | 1,202,880 | 314,608 |
| `csplit` | split-sections | GNU | 20 | 3.090 | 8.414 | 0.37× | 2,840,928 | 170,456 |
| `date` | format-utc | GNU | 20 | 2.357 | 2.149 | 1.10× | 1,215,936 | 148,264 |
| `df` | root-mount | GNU | 20 | 4.496 | 2.573 | 1.75× | 1,143,312 | 134,224 |
| `diff` | review-large-file | macOS | 20 | 4.135 | 6.443 | 0.64× | 1,215,776 | 367,936 |
| `diff3` | merge-independent-edits | macOS | 20 | 4.550 | 22.531 | 0.20× | 1,111,984 | 216,976 |
| `dos2unix` | convert-line-endings | dos2unix 7.4.2 | 20 | 3.664 | 51.009 | 0.07× | 1,147,680 | 87,656 |
| `du` | summary | GNU | 20 | 1.555 | 1.528 | 1.02× | 1,096,400 | 228,896 |
| `env` | isolated-environment | GNU | 20 | 1.382 | 1.803 | 0.77× | 1,113,664 | 132,560 |
| `envsubst` | expand-variable | GNU gettext | 20 | 1.256 | 2.269 | 0.55× | 1,056,688 | 96,304 |
| `envsubst` | template-stream | GNU gettext | 20 | 2.199 | 4.873 | 0.45× | 1,056,688 | 96,304 |
| `expand` | tab-separated-values | GNU | 20 | 2.121 | 9.461 | 0.22× | 1,104,848 | 112,376 |
| `expr` | calculate-block-count | GNU | 20 | 1.588 | 1.483 | 1.07× | 2,907,168 | 168,528 |
| `factor` | semiprime | GNU | 20 | 3.560 | 1.783 | 2.00× | 1,075,504 | 129,456 |
| `factor` | small-composite | GNU | 20 | 1.330 | 1.913 | 0.70× | 1,075,504 | 129,456 |
| `fd` | filtered-tree | fd | 20 | 7.185 | 10.130 | 0.71× | 3,345,152 | 3,020,288 |
| `file` | json-content | macOS | 20 | 1.454 | 0.951 | 1.53× | 1,134,304 | 713,808 |
| `findmnt` | root-target | None | 20 | 10.107 | — | — | 1,210,416 | — |
| `flock` | run-under-lock | flock 0.4.0 | 20 | 2.392 | 2.979 | 0.80× | 1,174,144 | 52,296 |
| `fmt` | normalize-paragraphs | GNU | 20 | 13.045 | 8.850 | 1.47× | 1,080,480 | 111,136 |
| `fold` | fold-records | GNU | 20 | 10.012 | 40.723 | 0.25× | 1,078,528 | 111,320 |
| `getconf` | character-bits | macOS | 20 | 1.267 | 0.846 | 1.50× | 1,053,648 | 183,632 |
| `getent` | protocol-query | None | 20 | 2.007 | — | — | 1,127,456 | — |
| `getopt` | normalize-options | getopt 1.1.6 | 20 | 1.358 | 1.577 | 0.86× | 1,097,344 | 52,120 |
| `groups` | current-groups | GNU | 20 | 2.652 | 3.373 | 0.79× | 1,058,528 | 93,544 |
| `gzip` | compress-file | macOS | 20 | 74.385 | 89.888 | 0.83× | 1,263,936 | 269,600 |
| `hexdump` | canonical | macOS | 20 | 6.107 | 44.082 | 0.14× | 1,105,136 | 217,776 |
| `hostname` | short-name | macOS | 20 | 1.462 | 1.196 | 1.22× | 1,034,480 | 166,528 |
| `iconv` | utf8-to-ascii | macOS | 20 | 4.237 | 103.791 | 0.04× | 1,103,504 | 134,832 |
| `id` | effective-uid | GNU | 20 | 1.376 | 1.717 | 0.80× | 1,075,296 | 111,264 |
| `join` | join-keys | GNU | 20 | 11.776 | 11.302 | 1.04× | 1,116,624 | 113,112 |
| `jq` | filter-records | macOS | 20 | 1.453 | 1.468 | 0.99× | 1,325,568 | 2,225,280 |
| `ln` | create-hard-link | GNU | 20 | 1.488 | 1.414 | 1.05× | 1,098,416 | 133,488 |
| `look` | sorted-prefix | macOS | 20 | 1.367 | 0.776 | 1.76× | 1,076,192 | 199,872 |
| `lsblk` | snapshot | None | 20 | 1.509 | — | — | 1,205,216 | — |
| `lscpu` | snapshot | None | 20 | 1.650 | — | — | 1,184,768 | — |
| `lsmem` | snapshot | None | 20 | 1.594 | — | — | 1,124,544 | — |
| `lspci` | captured-controller | pciutils 3.14.0 | 20 | 1.280 | 2.198 | 0.58× | 1,137,456 | 159,384 |
| `mkfifo` | create-fifos | GNU | 20 | 1.460 | 1.307 | 1.12× | 1,076,672 | 93,256 |
| `mktemp` | create-private-file | None | 20 | 1.401 | — | — | 1,098,416 | — |
| `mountpoint` | root | None | 20 | 3.967 | — | — | 1,055,952 | — |
| `mv` | rename-regular-file | GNU | 20 | 1.655 | 1.474 | 1.12× | 1,075,632 | 178,576 |
| `namei` | root | None | 20 | 1.603 | — | — | 1,092,896 | — |
| `nice` | current-priority | GNU | 20 | 1.374 | 1.710 | 0.80× | 1,099,088 | 93,176 |
| `nl` | nl-records | GNU | 20 | 7.218 | 19.127 | 0.38× | 1,124,816 | 169,040 |
| `nm` | inspect-object | macOS | 20 | 3.887 | 11.761 | 0.33× | 1,094,032 | 200,560 |
| `nproc` | thread-budget | GNU | 30 | 1.227 | 1.389 | 0.88× | 1,057,600 | 93,208 |
| `numfmt` | format-sizes | GNU | 20 | 14.694 | 23.837 | 0.62× | 1,107,024 | 130,632 |
| `objcopy` | extract-section | LLVM | 20 | 4.201 | 14.213 | 0.30× | 1,126,256 | 244,992 |
| `objdump` | dump-data | LLVM | 20 | 3.822 | 3.773 | 1.01× | 1,094,480 | 18,276,320 |
| `od` | hexadecimal-bytes | GNU | 20 | 1.890 | 18.509 | 0.10× | 1,166,912 | 114,000 |
| `od` | integer-words | GNU | 20 | 3.205 | 6.206 | 0.52× | 1,166,912 | 114,000 |
| `paste` | pair-files | macOS | 35 | 8.469 | 389.664 | 0.02× | 1,076,944 | 199,744 |
| `patch` | apply-middle-hunk | macOS | 20 | 2.749 | 17.881 | 0.15× | 1,139,504 | 351,072 |
| `patchelf` | read-search-path | patchelf 0.18.0 | 20 | 1.562 | 1.434 | 1.09× | 1,119,536 | 289,832 |
| `pathchk` | portable-names | GNU | 20 | 1.431 | 1.369 | 1.05× | 1,054,160 | 93,240 |
| `pkg-config` | expand-package-flags | pkgconf-lite | 20 | 1.301 | 1.378 | 0.94× | 1,136,752 | 120,784 |
| `pr` | paginate-report | GNU | 20 | 12.930 | 35.600 | 0.36× | 946,192 | 133,312 |
| `printenv` | named-variable | GNU | 30 | 1.232 | 1.444 | 0.85× | 1,052,848 | 93,304 |
| `printf` | format-repeated-rows | GNU | 20 | 1.350 | 1.309 | 1.03× | 1,055,712 | 110,664 |
| `ranlib` | index-symbols | LLVM | 20 | 1.769 | 9.319 | 0.19× | 1,126,448 | 125,032 |
| `readelf` | dump-symbol-names | LLVM | 20 | 1.825 | 13.060 | 0.14× | 1,096,192 | 1,825,280 |
| `readlink` | read-stored-target | GNU | 20 | 1.317 | 1.206 | 1.09× | 1,074,224 | 112,232 |
| `realpath` | resolve-directory-link | GNU | 20 | 1.335 | 1.364 | 0.98× | 1,074,160 | 112,808 |
| `rev` | reverse-lines | macOS | 35 | 6.773 | 116.308 | 0.06× | 1,057,136 | 166,672 |
| `rg` | matching-lines | ripgrep | 20 | 9.617 | 11.449 | 0.84× | 3,368,272 | 6,589,088 |
| `rm` | remove-tree | GNU | 20 | 16.821 | 15.028 | 1.12× | 1,076,928 | 132,192 |
| `rmdir` | remove-empty-parents | GNU | 20 | 1.378 | 1.292 | 1.07× | 1,054,592 | 93,688 |
| `sed` | substitute-text | macOS | 20 | 25.410 | 28.777 | 0.88× | 2,953,904 | 268,256 |
| `seq` | fractional-sequence | GNU | 20 | 1.517 | 1.954 | 0.78× | 1,072,528 | 110,848 |
| `seq` | integer-sequence | GNU | 20 | 2.095 | 2.011 | 1.04× | 1,072,528 | 110,848 |
| `setsid` | start-session | util-linux 2.40.4 | 20 | 2.254 | 1.977 | 1.14× | 1,096,000 | 34,984 |
| `shuf` | sample-records | GNU | 20 | 5.280 | 5.660 | 0.93× | 1,124,352 | 114,024 |
| `size` | inspect-object | LLVM | 20 | 3.565 | 3.405 | 1.05× | 1,075,520 | 4,221,296 |
| `sleep` | zero-duration | GNU | 30 | 1.238 | 1.410 | 0.88× | 1,052,048 | 93,528 |
| `sort` | sort-records | GNU | 20 | 11.591 | 20.008 | 0.58× | 1,116,480 | 175,056 |
| `split` | split-lines | GNU | 20 | 6.830 | 4.062 | 1.68× | 1,102,800 | 134,088 |
| `sponge` | buffer-before-write | moreutils | 35 | 8.849 | 2.816 | 3.14× | 1,083,680 | 36,136 |
| `stat` | size-and-mode | GNU | 20 | 4.148 | 2.764 | 1.50× | 1,193,024 | 151,048 |
| `strings` | full-file | macOS | 20 | 13.917 | 20.610 | 0.68× | 1,127,808 | 200,560 |
| `strip` | strip-debug-info | LLVM | 20 | 2.060 | 9.175 | 0.22× | 1,287,104 | 244,992 |
| `sum` | bsd-file | GNU | 20 | 8.202 | 9.381 | 0.87× | 1,099,200 | 111,120 |
| `sum` | sysv-file | GNU | 20 | 2.346 | 2.578 | 0.91× | 1,099,200 | 111,120 |
| `sync` | flush-file | GNU | 20 | 4.531 | 1.289 | 3.51× | 1,051,904 | 93,240 |
| `tac` | tac-records | GNU | 20 | 4.523 | 7.063 | 0.64× | 1,076,544 | 169,488 |
| `tar` | create-archive | macOS | 20 | 3.853 | 4.686 | 0.82× | 1,430,608 | 421,904 |
| `tee` | copy-to-two-files | macOS | 35 | 9.488 | 8.775 | 1.08× | 1,106,736 | 166,576 |
| `test` | compare-integers | GNU | 20 | 1.372 | 1.338 | 1.03× | 739,600 | 109,752 |
| `timeout` | run-child | GNU | 20 | 4.298 | 4.542 | 0.95× | 1,299,760 | 111,544 |
| `tr` | lowercase | GNU | 20 | 6.708 | 6.972 | 0.96× | 1,070,448 | 111,840 |
| `tree` | small-checkout | Tree | 20 | 1.575 | 1.675 | 0.94× | 2,312,320 | 111,544 |
| `truncate` | extend-one-file | GNU | 20 | 1.327 | 1.235 | 1.07× | 1,055,584 | 110,712 |
| `tsort` | order-chain | GNU | 20 | 7.278 | 7.340 | 0.99× | 1,098,304 | 93,688 |
| `tty` | terminal | macOS | 20 | 1.451 | 0.816 | 1.78× | 1,052,592 | 166,528 |
| `uname` | kernel-name | GNU | 20 | 1.338 | 1.710 | 0.78× | 1,050,640 | 93,048 |
| `unexpand` | compress-blank-runs | GNU | 20 | 4.725 | 12.540 | 0.38× | 1,105,344 | 112,488 |
| `unix2dos` | convert-line-endings | dos2unix 7.4.2 | 20 | 3.522 | 54.123 | 0.07× | 1,147,680 | 87,656 |
| `unzip` | decode-member | macOS | 20 | 11.838 | 22.168 | 0.53× | 1,248,720 | 682,928 |
| `users` | list-active-logins | GNU | 20 | 2.210 | 318.640 | 0.01× | 811,088 | 93,576 |
| `which` | explicit-path | macOS | 30 | 1.343 | 0.761 | 1.77× | 1,054,912 | 166,800 |
| `who` | list-active-logins | GNU | 20 | 2.814 | 351.181 | 0.01× | 895,648 | 112,528 |
| `whoami` | effective-user | GNU | 20 | 1.766 | 2.343 | 0.75× | 1,012,080 | 93,064 |
| `xargs` | batch-arguments | macOS | 20 | 11.794 | 12.175 | 0.97× | 1,160,032 | 217,616 |
| `xxd` | addressed-file | macOS | 35 | 39.260 | 163.331 | 0.24× | 1,139,968 | 216,752 |
| `xxd` | plain-file | macOS | 35 | 20.037 | 291.809 | 0.07× | 1,139,968 | 216,752 |
| `xz` | compress-file | XZ Utils | 20 | 368.440 | 304.927 | 1.21× | 1,330,144 | 114,416 |
| `yes` | 64-MiB-pipe | GNU | 20 | 11.855 | 34.868 | 0.34× | 1,052,080 | 93,008 |
| `zip` | create-archive | macOS | 20 | 69.038 | 91.788 | 0.75× | 1,269,584 | 617,856 |
| `zstd` | compress-file | Zstandard | 20 | 6.926 | 7.703 | 0.90× | 1,632,288 | 233,312 |

The `yes` run timed a shell pipeline outside the harness because the command normally writes indefinitely. Both producers fed `/usr/bin/head -c 67108864 > /dev/null`. Verification checked the first 64 MiB byte for byte and confirmed that closing the pipe terminated each producer with SIGPIPE. The report retained all 20 samples and omitted the warmup count.

## Apple reference follow-up

Five workloads had byte-identical output on macOS after aligning the native argument order for `cal`, selecting a UTF-8 locale for `wc`, and giving `ls` a fixed list of eight file operands. Directory listings retain their original ordering and formatting differences. Each executable ran 20 times after three warmups. These pairs are separate from the earlier candidate-only measurements. [Download the Apple comparison samples](measurements/2026-12-09-apple-references.csv)

| Command | Workload | Locale | Sanctuary (ms) | macOS (ms) | Ratio |
| --- | --- | --- | ---: | ---: | ---: |
| `cal` | leap-month | `C` | 2.461 | 1.411 | 1.74× |
| `cal` | whole-year | `C` | 2.278 | 1.540 | 1.48× |
| `ls` | explicit-files | `C` | 2.651 | 0.871 | 3.04× |
| `wc` | all-counts | `C.UTF-8` | 17.589 | 9.287 | 1.89× |
| `wc` | unicode-characters | `C.UTF-8` | 4.594 | 13.473 | 0.34× |

## Buffered `comm` follow-up

A later build of `comm` buffers output. The same two suites verified output against macOS `/usr/bin/comm`, then took 20 fresh samples per executable after three warmups. Both medians improved. The totals at the top of this page retain the original results. [Download the follow-up samples](measurements/2026-12-09-comm-buffered.csv)

| Workload | Earlier Sanctuary (ms) | Earlier reference (ms) | Buffered Sanctuary (ms) | Fresh reference (ms) | Buffered/reference |
| --- | ---: | ---: | ---: | ---: | ---: |
| all-columns | 52.368 | 14.056 | 5.911 | 15.585 | 0.38× |
| shared-only | 29.121 | 10.803 | 5.293 | 11.681 | 0.45× |

A separate checkout at commit `7b149fb3` repeated these workloads with its own pinned November 20 nightly and locked dependencies. On `all-columns`, Sanctuary took 6.025 ms against 16.078 ms. On `shared-only`, it took 5.663 ms against 11.448 ms. Each number is a median of 20 new samples after three warmups. [Download the locked-build samples](measurements/2026-12-09-comm-locked.csv)

## Seeking file suffixes in tail

Commit `f8923cba` reads a regular file backward in blocks to find the last requested lines. A redirected file uses the same path, including its current offset. A real pipe still uses a bounded stream buffer. The executable accepts stdin when no file operand is supplied. The two independent comparisons used the prior compact executable (`c70107a0`) and GNU coreutils 9.12, including byte-for-byte preflight and 20 samples per executable after three warmups. [Download all 240 tail samples](measurements/2026-12-10-tail-suffix.csv)

| Workload | Previous (ms) | New (ms) | New/previous | GNU (ms) | New (ms) | New/GNU |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| file-lines | 11.249 | 4.859 | 0.43× | 3.492 | 5.118 | 1.47× |
| last-lines-stdin | 10.804 | 5.221 | 0.48× | 3.390 | 5.198 | 1.53× |
| last-bytes-file | 5.002 | 4.437 | 0.89× | 3.090 | 4.338 | 1.40× |

The new executable was 1,372,192 bytes. The previous build was 1,388,880 bytes and GNU tail was 131,800 bytes. In separate compatibility checks, all 432 comparisons against GNU coreutils matched for named files, piped input, redirected input and a file descriptor positioned in the middle of its input.

## Bounded output in the package harness

The `yes` suite at commit `344b6809` measures 64 MiB from an unbounded producer. Preflight compares all bytes and verifies that both producers terminated with SIGPIPE after the reader closed. The timed workload launches Bash, the producer and `/usr/bin/head` on each run. It used the compact release executable from `c70107a0` and the Apple system reference, with three warmups and 20 samples per executable. The Sanctuary median was 16.032 ms versus 13.327 ms for Apple (1.20×). The executables were 811,552 and 3,363,136 bytes respectively. The older development comparison used GNU coreutils. [Download the bounded pipeline samples](measurements/2026-12-09-bounded-yes.csv)

## Repeat a workload

From the repository root, build the selected command and the input generator. Supply the reference executable explicitly when several implementations are installed. For example, on macOS run the `true` startup workload. It requires no generated input.

```sh
cargo build --release --locked -p true
uv run --locked sdev bench buildins/true/benches/cli-bench.toml --reference /usr/bin/true --warmup 3 --runs 20
```

The benchmark writes the suite, per-workload Hyperfine reports and execution metadata to `target/benchmarks/`. The case definitions specify input generators, arguments and setup. [Benchmark guide](../tools/cli-bench/README.md)
