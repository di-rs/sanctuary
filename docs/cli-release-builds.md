# Building release binaries

Build a command with `cargo build --release --locked -p comm`. The workspace release profile uses thin link-time optimization and strips symbols from the executable. For a diagnostic release with symbols, set `CARGO_PROFILE_RELEASE_STRIP=none` and `CARGO_PROFILE_RELEASE_DEBUG=1`.

## Size and runtime

Two clean build directories used the same source at `7b149fb3`, the branch’s locked dependency graph and the pinned November 20 Rust nightly. The Mac ran arm64 macOS 27.2.1. One build used the original Cargo release settings. The other enabled thin LTO and symbol stripping. The ten measured executables shrank by 26.4–30.8%.

| Executable | Original bytes | Revised bytes |
| --- | ---: | ---: |
| `comm` | 1,945,880 | 1,389,456 |
| `true` | 1,548,392 | 1,071,520 |
| `false` | 1,548,408 | 1,071,520 |
| `cat` | 1,949,168 | 1,389,184 |
| `grep` | 4,154,184 | 3,056,736 |
| `head` | 1,952,792 | 1,389,120 |
| `wc` | 1,945,856 | 1,372,544 |
| `pwd` | 2,361,680 | 1,682,544 |
| `echo` | 1,894,600 | 1,322,464 |
| `biggie` | 2,375,304 | 1,690,576 |

The harness checked outputs before running Hyperfine with three warm-ups and twenty samples per build. The nine workload medians on this machine ranged from 0.79 to 0.99 times the previous build’s median. These ratios compare two builds of Sanctuary. Use a separate run against an independent system executable to assess parity with the original utility.

[Release profile samples](measurements/2026-12-09-release-profile.csv) · [Benchmark runner](../tools/cli-bench/README.md)
