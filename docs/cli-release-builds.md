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

The default-profile `true` samples fell from 3.376 ms on the first run to 2.081 ms on the last. Run order can affect this startup comparison. On December 10, an arm64 macOS 27.2.1 machine repeated the `true` success workload from commit `5134a121` with the locked dependencies and pinned compiler. Building just `true` with an empty target directory took 3.007 s with default release settings (`CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_STRIP=none`) and 3.996 s with the compact settings. Both builds used `cargo build --release --locked --offline -p true` and an existing dependency download cache. The default build ran first. Each build time is one observation.

A Python driver checked exit status 0 and empty output for both executables, warmed each up five times, then alternated which executable ran first in 20 paired rounds. It used a monotonic timer around each subprocess with stdin, stdout and stderr connected to the null device. Median wall times including process launch and the driver’s wait were 23.460 ms (default) and 22.622 ms (compact). Other builds were active on this machine. These samples describe that session and use a different timing method from the Hyperfine series. [Ordered startup samples and build times](measurements/2026-12-10-true-profile-order.csv)

[Release profile samples](measurements/2026-12-09-release-profile.csv) · [Benchmark runner](../tools/cli-bench/README.md)


## Distribution profile

The playground image builds its Rust binaries with `--profile cli-dist`. Use
`cargo build --locked --profile cli-dist -p cat` for the same profile on the
host. The executable lives in `target/cli-dist/cat`. Pass the Docker build
argument `CLI_PROFILE=dev` for a faster edit-and-rebuild cycle.

This profile uses size-oriented compiler optimization, fat link-time optimization,
one compilation unit and symbol stripping. A controlled comparison used the same
source at `29838e76`, toolchain, Mac and locked dependencies. Across ten commands
with timing workloads, executables shrank by 29–34% relative to the already
stripped thin-LTO release. Each workload used three warm-ups and twenty measured
runs per executable after the harness checked output equality.

| Command | Workload | Distribution median / release median |
| --- | --- | ---: |
| `basename` | strip-suffix | 0.70× |
| `basename` | multiple-names | 1.05× |
| `cat` | copy-text | 0.98× |
| `cat` | number-and-squeeze | 1.08× |
| `false` | failure | 0.79× |
| `fmt` | normalize-paragraphs | 1.06× |
| `grep` | matching-lines | 0.97× |
| `grep` | count-alternation | 1.04× |
| `jq` | filter-records | 0.96× |
| `rg` | matching-lines | 1.00× |
| `tail` | file-lines | 0.80× |
| `tail` | last-bytes-file | 0.97× |
| `tail` | last-lines-stdin | 0.99× |
| `true` | success | 0.80× |
| `xargs` | batch-arguments | 1.39× |

Ratios below one favor the distribution profile. The largest slowdown in this
sample was `xargs` batching child processes. The ordinary release profile is
also available for that workload. macOS executable sizes measure the individual
files on disk. They exclude operating-system libraries and are not Linux image
layer sizes.

For a repeat measurement, alternate which profile runs first in each pair of batches. Record the execution order alongside each sample. In this run the first seven distribution-profile samples for `xargs` had a median of 12.10 ms and the last thirteen had a median of 17.46 ms.

[Raw timing samples, executable sizes and SHA-256 digests](measurements/2026-12-10-cli-distribution-profile.csv)
