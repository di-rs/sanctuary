# Linux command roadmap

Sanctuary's first compatibility targets are the utilities a coding agent uses to
find a file, inspect a few lines, change the working tree and check its work.
The tables prioritize 216 Linux command names. A name here is a target for
evaluation. See the [command index](../README.md#commands) for packages you can
run today and each package's README for its supported behavior.

## Choose the next change

At the [180-command release](https://github.com/di-rs/sanctuary/tree/8407ab5e330609a761d928bc44b7295c4b58385e),
all 48 first-priority names appeared in the command index, along with 69 of 81
second-priority names and 48 of 87 third-priority names.

On December 11, 2026, 132 of the 180 builtin catalogs declared an automatic
Linux reference case and 16 declared one for macOS. Together they covered 143
commands. The Linux ARM64 run matched 1,000 cases and skipped 1,132 across all
180 catalogs. After the `locate` fixture fix, macOS matched 429 and skipped 152
in its 16 applicable catalogs. Native Rust tests and GNU smoke tests provide
additional coverage. [Linux comparison](https://github.com/di-rs/sanctuary/pull/549) ·
[macOS comparison](https://github.com/di-rs/sanctuary/pull/553)

Three first-priority commands show how to test filesystem changes against GNU.
When two sources share a destination name, `cp` and `mv` return 1, keep the
first result and process a later operand. The verifier compares the remaining
paths, bytes and permission bits. With two existing regular files, `ln source dest`
returns 1 and preserves the original destination. With `-f`, it returns 0 and
both names refer to the original source inode. [Copy and move comparisons](https://github.com/di-rs/sanctuary/pull/558) ·
[Hard-link comparisons](https://github.com/di-rs/sanctuary/pull/559)

Counting these three catalogs brings automatic host-reference coverage to 146
of the 180 release builtins. For the remaining 34, choose an observable effect
and check it against an independent program. [CLI development guide](cli-development.md)

## Why this order

In the Terminal-Lego study, `ls` and file reads with `cat` accounted for 65.4%
of 138,488 observation commands. The same study counted `mkdir`, `chmod` and
`cp` among the most frequent actions. These figures describe a particular
terminal-agent benchmark. The remaining choices reflect how well a command
fits a coding workflow, how widely its interface is available on Linux, and
whether the command can be tested in isolation. The order within a row is editorial.
[Terminal-Lego, appendix D, tables 19–20](https://arxiv.org/html/2606.03461v1#A4.SS2)

Git, Bash, Python, Cargo and package managers matter to those workflows too.
Use the upstream programs in end-to-end scenarios. Recreating their runtimes
would give less evidence about the CLI harness than exercising a real pipeline
through two independently tested Sanctuary utilities.

## First priority · inspect and edit a checkout

Start with byte-level behavior. An agent should be able to locate the same file,
read the same bytes and branch on the same exit status as with the reference.

| Task | Command candidates (48) |
| --- | --- |
| Inspect a checkout | `pwd`, `ls`, `cat`, `head`, `tail`, `wc`, `nl`, `file`, `stat`, `tree`, `bat` |
| Find code and compare edits | `rg`, `grep`, `find`, `fd`, `diff`, `cmp`, `locate` |
| Shape a pipeline | `sed`, `awk`, `cut`, `sort`, `uniq`, `tr`, `tee`, `xargs`, `jq`, `printf`, `echo` |
| Manage a working tree | `mkdir`, `touch`, `cp`, `mv`, `rm`, `chmod`, `ln`, `mktemp`, `readlink`, `realpath`, `basename`, `dirname` |
| Check a result | `test`, `true`, `false`, `env`, `which`, `timeout`, `sha256sum` |

## Second priority · process data and artifacts

These programs add multi-input streams, archives, filesystem metadata and child
processes. Test both a short invocation and a realistic input that exercises
the relevant resource, such as a directory tree or a file larger than RAM.

| Task | Command candidates (81) |
| --- | --- |
| Combine or restructure text | `comm`, `join`, `paste`, `split`, `csplit`, `fold`, `fmt`, `expand`, `unexpand`, `tac`, `rev`, `column`, `shuf`, `tsort`, `sd`, `seq`, `yes` |
| Inspect and transform bytes | `od`, `hexdump`, `xxd`, `strings`, `base64`, `base32`, `basenc`, `iconv`, `dos2unix` |
| Inspect filesystem layout and sizes | `du`, `df`, `lsblk`, `findmnt`, `mountpoint`, `namei`, `dust` |
| Copy and package artifacts | `install`, `rmdir`, `unlink`, `truncate`, `dd`, `sync`, `tar`, `gzip`, `bzip2`, `xz`, `zstd`, `zip`, `unzip`, `cpio`, `rsync`, `pathchk` |
| Check file contents | `cksum`, `md5sum`, `sha1sum`, `sha224sum`, `sha384sum`, `sha512sum`, `b2sum`, `diff3`, `patch` |
| Control a process | `sleep`, `time`, `nice`, `nohup`, `setsid`, `flock`, `ps`, `pgrep` |
| Read the execution environment | `free`, `uptime`, `nproc`, `uname`, `hostname`, `id`, `whoami`, `printenv`, `getconf`, `getent`, `date` |
| Read structured data and logs | `yq`, `mlr`, `xmlstarlet`, `less` |

Sanctuary defers the standalone `zstd` command until a streaming codec meets
the workspace license policy. For `.zst` files, install a system `zstd`
executable in the environment where the command will run.

## Third priority · inspect Linux hosts and toolchains

These cover narrower workflows or depend on a kernel interface, installed
database, terminal, daemon or network service. Give each command a controlled
reference environment before making compatibility claims.

| Task | Command candidates (87) |
| --- | --- |
| Explore host state | `lscpu`, `lsmem`, `lslocks`, `lsof`, `lsipc`, `lsns`, `ipcs`, `locale`, `hostnamectl`, `timedatectl`, `systemctl`, `journalctl`, `lslogins`, `lspci`, `lsusb` |
| Inspect processes and resource limits | `top`, `pstree`, `pidof`, `prlimit`, `taskset`, `chrt`, `ionice`, `vmstat`, `mpstat`, `pidstat`, `iostat`, `sar`, `lsfd`, `numactl` |
| Inspect ownership and file metadata | `chown`, `chgrp`, `chattr`, `setfacl`, `setfattr`, `getfattr`, `filefrag`, `groups`, `who`, `users`, `logname`, `lsattr`, `getfacl` |
| Compose shell jobs | `expr`, `factor`, `pr`, `stdbuf`, `getopt`, `envsubst`, `sponge`, `parallel`, `watch`, `ts`, `pv`, `numfmt` |
| Inspect service connectivity | `ip`, `ss`, `ping`, `dig`, `host`, `curl`, `wget` |
| Read and write archives | `ar`, `ranlib`, `lz4`, `brotli`, `lzip`, `bsdtar`, `zipinfo`, `7zz` |
| Inspect build outputs | `readelf`, `nm`, `objdump`, `objcopy`, `size`, `strip`, `addr2line`, `c++filt`, `ldd`, `patchelf`, `pkg-config` |
| Navigate terminals and read documentation | `fzf`, `man`, `apropos`, `tldr`, `cal`, `tput`, `script` |

## Choose the reference before implementing

For plain file and text operations, start with a pinned GNU release. For host
inspection use the project that owns the Linux interface. BusyBox provides a
second point of comparison for small installations. Where programs share a name,
record the provider explicitly, such as Mike Farah's `yq` or GNU Awk for `awk`.
Invoke the reference by absolute path so a renamed Sanctuary binary or shell
builtin cannot supply its own expected output.
[GNU coreutils](https://github.com/coreutils/coreutils) ·
[util-linux](https://github.com/util-linux/util-linux) ·
[procps-ng](https://gitlab.com/procps-ng/procps) ·
[GNU Binutils](https://sourceware.org/binutils/docs/binutils/) ·
[BusyBox](https://busybox.net/downloads/BusyBox.html) ·
[yq](https://github.com/mikefarah/yq)

For example, a test of `tee` writing to two destinations should check stdout,
both files and the exit status when one destination fails.
For `sort`, choose the locale, record separator and ordering before collecting
fixtures. Commands such as `rg` and `fd` already have Rust upstreams. An upstream
binary is a useful reference. Credit a Sanctuary implementation only for Rust
code that performs the operation itself.
[ripgrep](https://github.com/BurntSushi/ripgrep) ·
[fd](https://github.com/sharkdp/fd)

## What earns a portfolio claim

A package author owns its README, fixtures, demo and benchmark. Document the
exact interface implemented, including unsupported flags and platform differences.
A passing pipeline should agree with an independent reference on bytes, exit
status and filesystem effects. Report how many reference cases the harness
selected, matched and skipped on each OS, with the reasons for skips. Count
a command toward verified coverage only when an independent comparison ran.
Include failure cases such as a missing operand,
an unreadable path or a closed output pipe when relevant. The
[CLI development guide](cli-development.md) describes the package checks.

For a speed claim, benchmark the same workload with both release binaries on
the same host, verify their outputs first and publish the repetitions and timing
spread. Measure cold process startup separately from sustained throughput. For
a size claim, record executable bytes, stripping, target architecture, linkage
and required shared libraries. A symlink to a multicall binary needs the size of
its backing executable. Report individual wins and regressions with the tested
input and reference version.
[Benchmark guide](../tools/cli-bench/README.md)
