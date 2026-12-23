# Sanctuary

![Source nonblank lines](https://raw.githubusercontent.com/di-rs/sanctuary/chore/badges/loc.svg)

Sanctuary runs shell scripts in isolated sandboxes and keeps them running when
the service that manages them restarts or crashes. You submit a script, and collect
its output, saved files and exit status later by job ID.

- [Boxie](packages/boxie/README.md) is the sandbox service. It isolates each
  script with gVisor and records its outcome.
- [Shish](packages/shish/README.md) is the shell that runs the scripts, written
  in Rust.
- The [commands](#commands) are standalone Rust versions of Unix utilities. They
  come with a harness that compares each one with an independent implementation.

A job survives a supervisor restart on the same host. Terminal sessions do not,
and nothing yet recovers a job after its host is lost. The
[project direction](docs/platform-direction.md) says what comes next.

## Run a script that survives a crash

With uv and Docker Compose, from the repository root:

```sh
uv run --locked sdev boxie up
uv run --locked sdev boxie run script.sh
```

The first start compiles Shish in Docker and can take several minutes. The
[walkthrough](packages/boxie/docs/run-a-script.md) crashes the supervisor while a
script runs, then collects its result.

## Explore the command harness

[Building CLIs with agents](https://sanctuary-docs.vercel.app/harness/) follows a
passing test that hid a bug in `tail`. Explore the [TOML test framework](https://sanctuary-docs.vercel.app/testing/)
and the [development tools](https://sanctuary-docs.vercel.app/tools/).
Trace [which checks a patch triggers](https://sanctuary-docs.vercel.app/tools/checks/),
[compare benchmark samples](https://sanctuary-docs.vercel.app/tools/bench/)
or [record a browser demo](https://sanctuary-docs.vercel.app/tools/record/).
The [Sanctuary architecture guide](https://sanctuary-docs.vercel.app/architecture/)
explains how the commands, Shish, the playground and Boxie fit together.

Use the [command index](#commands) to find a package in this checkout or the
[Linux command roadmap](docs/cli-roadmap.md) to choose work.

## Try a command

From the repository root with rustup installed, run the workspace's `echo`.
Cargo selects the [pinned Rust toolchain](rust-toolchain.toml).

```sh
cargo run --quiet --locked -p echo -- hello world
```

The command prints `hello world` followed by a newline. Each package manual
lists the flags and platform behavior that Sanctuary supports.

To check a command, follow the [CLI development guide](docs/cli-development.md)
to set up the toolchain, then run `uv run --locked sdev check echo`. The
[development launcher](tools/sanctuary-dev/README.md) also opens the fixture,
benchmark, recording and playground tools.

## Try the browser playground

When a pull request has a ready playground preview, open its link to try the
commands without building them locally. The [playground guide](tools/cli-playground/README.md#use-a-preview)
explains sessions, sample files, and switching builds.

To run the playground and all CLIs locally with Docker Compose:

```sh
uv run --locked sdev local up
```

The [local development guide](docs/local-development.md) covers setup, console
output, rebuilding, shutdown, and the separate full Boxie service setup.

## Applications

[Boxie](packages/boxie/README.md) runs scripts and terminals in isolated sandboxes
through a private service API. The [command index](#commands) includes Shish and
the other Rust applications.

## Commands

<!-- BEGIN generated CLI index -->

| Command | Purpose |
| --- | --- |
| [addr2line](buildins/addr2line/README.md) | Map addresses in ELF build artifacts to source file names and line numbers. |
| [ar](buildins/ar/README.md) | Create, update, inspect, and extract Unix data archives. |
| [arch](buildins/arch/README.md) | Print the machine hardware name. |
| [awk](buildins/awk/README.md) | Select records and print fields from text streams. |
| [b2sum](buildins/b2sum/README.md) | Compute and verify variable-length BLAKE2b checksums. |
| [base32](buildins/base32/README.md) | Encode or decode Base32 data. |
| [base64](buildins/base64/README.md) | Encode or decode Base64 data. |
| [basename](buildins/basename/README.md) | Print the final component of each path, optionally removing a suffix. |
| [basenc](buildins/basenc/README.md) | Encode and decode binary data using a selected alphabet. |
| [bat](buildins/bat/README.md) | Read source files with syntax colors, line numbers and line ranges. |
| [bc](buildins/bc/README.md) | Evaluate infix decimal expressions and assignments from files or stdin. |
| [biggie](packages/biggie/README.md) | A tool to generate large files |
| [cal](buildins/cal/README.md) | cal prints a month or year as a Sunday-first text calendar. |
| [cat](buildins/cat/README.md) | cat concatenates UTF-8 text files or piped input to standard output. |
| [chattr](buildins/chattr/README.md) | Add or remove Linux inode flags on files and directories. |
| [chgrp](buildins/chgrp/README.md) | Change the group of files and directory trees. |
| [chmod](buildins/chmod/README.md) | Change Unix permission bits on files and directories. |
| [chown](buildins/chown/README.md) | Change the owner and group of files and directory trees. |
| [chrt](buildins/chrt/README.md) | Inspect Linux scheduling policies and real-time priorities. |
| [cksum](buildins/cksum/README.md) | Print the POSIX CRC checksum and byte count of each input. |
| [clear](buildins/clear/README.md) | Clear the terminal screen and optionally its scrollback. |
| [cli-testing](tools/cli-testing/README.md) | Shared process setup and byte-exact fixtures for CLI integration tests |
| [cmp](buildins/cmp/README.md) | Compare two inputs byte by byte. |
| [column](buildins/column/README.md) | Align text into a table or a column-first list. |
| [comm](buildins/comm/README.md) | comm compares two sorted text inputs and prints lines unique to either input or common to both. |
| [cp](buildins/cp/README.md) | Copy regular files and directory trees. |
| [cpio](buildins/cpio/README.md) | Create, inspect, and extract newc archives from streamed file lists. |
| [csplit](buildins/csplit/README.md) | Split an input at line numbers or regular-expression matches. |
| [cut](buildins/cut/README.md) | cut selects fields, Unicode characters, or bytes from text input. |
| [date](buildins/date/README.md) | Format the current time, a Unix timestamp, or a file modification time. |
| [dc](buildins/dc/README.md) | Evaluate decimal stack programs with registers and exact arithmetic. |
| [dd](buildins/dd/README.md) | Copy byte blocks with configurable sizes, offsets and record counts. |
| [df](buildins/df/README.md) | Report filesystem capacity, availability and inode usage. |
| [diff](buildins/diff/README.md) | Compare two files and emit normal or unified differences. |
| [diff3](buildins/diff3/README.md) | Compare or merge three versions of a text file. |
| [dirname](buildins/dirname/README.md) | Print the directory portion of each path. |
| [dos2unix](buildins/dos2unix/README.md) | Convert text to Unix line endings. |
| [du](buildins/du/README.md) | Summarize allocated disk space and apparent file sizes. |
| [echo](buildins/echo/README.md) | echo prints its text arguments separated by spaces. |
| [env](buildins/env/README.md) | Print the environment or execute a program with adjusted variables. |
| [envsubst](buildins/envsubst/README.md) | Substitute environment variables in a byte stream. |
| [expand](buildins/expand/README.md) | Convert tabs to spaces at configurable tab stops. |
| [expr](buildins/expr/README.md) | Evaluate integer, string, and matching expressions. |
| [factor](buildins/factor/README.md) | Print the prime factors of unsigned integers. |
| [false](buildins/false/README.md) | false exits with status 1 and produces no output. |
| [fd](buildins/fd/README.md) | Find files by name, type and extension using repository ignore rules. |
| [file](buildins/file/README.md) | Identify file contents, MIME types and character encodings. |
| [find](buildins/find/README.md) | find recursively lists paths filtered by entry type and filename regular expressions. |
| [findmnt](buildins/findmnt/README.md) | Find mounted filesystems by path, source or filesystem type. |
| [flock](buildins/flock/README.md) | Acquire a file lock while running a command. |
| [fmt](buildins/fmt/README.md) | Join paragraphs and wrap text at word boundaries. |
| [fold](buildins/fold/README.md) | Wrap lines to a fixed width. |
| [free](buildins/free/README.md) | Display physical memory and swap usage from Linux procfs. |
| [getconf](buildins/getconf/README.md) | Query system and filesystem configuration limits. |
| [getent](buildins/getent/README.md) | Query account, host, service and protocol databases. |
| [getfacl](buildins/getfacl/README.md) | Inspect POSIX access permissions and Linux default ACLs. |
| [getfattr](buildins/getfattr/README.md) | Read extended attributes and their byte values. |
| [getopt](buildins/getopt/README.md) | Normalize short and long options for shell scripts. |
| [grep](buildins/grep/README.md) | Search UTF-8 input for lines matching a regular expression. |
| [groups](buildins/groups/README.md) | List group memberships for the current process or named accounts. |
| [gzip](buildins/gzip/README.md) | Compress or decompress gzip streams and files. |
| [head](buildins/head/README.md) | head prints the beginning of files or piped input. |
| [hexdump](buildins/hexdump/README.md) | Display binary files as hexadecimal words or canonical hex and ASCII. |
| [hostname](buildins/hostname/README.md) | Print the running system's host name. |
| [iconv](buildins/iconv/README.md) | Convert text streams between Unicode and single-byte character encodings. |
| [id](buildins/id/README.md) | Print user and group identities for the current process or a named account. |
| [install](buildins/install/README.md) | Install files or create directories with explicit permissions. |
| [join](buildins/join/README.md) | Join sorted inputs on a matching field. |
| [jq](buildins/jq/README.md) | Query streams of JSON values with path, selection and pipeline filters. |
| [kara](packages/kara/README.md) | A small modal terminal text editor |
| [last](buildins/last/README.md) | Show login history and session durations from a wtmp database. |
| [link](buildins/link/README.md) | Create a hard link to an existing file. |
| [ln](buildins/ln/README.md) | Create hard and symbolic filesystem links. |
| [locate](buildins/locate/README.md) | Search filename databases without traversing directories. |
| [look](buildins/look/README.md) | Find records beginning with a prefix in a sorted dictionary. |
| [ls](buildins/ls/README.md) | ls lists files and immediate directory contents on Unix systems. |
| [lsattr](buildins/lsattr/README.md) | List Linux inode flags for files and directories. |
| [lsblk](buildins/lsblk/README.md) | List Linux block devices and their partition sizes. |
| [lscpu](buildins/lscpu/README.md) | Report Linux CPU topology from sysfs and procfs. |
| [lslocks](buildins/lslocks/README.md) | Report Linux file locks and their owner processes. |
| [lsmem](buildins/lsmem/README.md) | Summarize online and offline Linux memory blocks. |
| [lsns](buildins/lsns/README.md) | List visible Linux namespaces and their member processes. |
| [lspci](buildins/lspci/README.md) | List PCI functions by address, device class and vendor. |
| [lsusb](buildins/lsusb/README.md) | List USB devices by bus, address, vendor and product. |
| [lz4](buildins/lz4/README.md) | Compress and decompress streaming LZ4 frames. |
| [mkdir](buildins/mkdir/README.md) | mkdir creates directories, including missing parent directories by default. |
| [mkfifo](buildins/mkfifo/README.md) | Create named pipes with Unix permission modes. |
| [mktemp](buildins/mktemp/README.md) | Atomically create a private temporary file or directory. |
| [mountpoint](buildins/mountpoint/README.md) | Test whether a path is a filesystem mount point. |
| [mv](buildins/mv/README.md) | Rename files, directories and symbolic links on one filesystem. |
| [namei](buildins/namei/README.md) | Trace a pathname through directories and symbolic links. |
| [nice](buildins/nice/README.md) | Print the current scheduling priority or execute a command at an adjusted priority. |
| [nl](buildins/nl/README.md) | Number lines within logical pages. |
| [nm](buildins/nm/README.md) | List and filter the symbols in ELF object files. |
| [nproc](buildins/nproc/README.md) | Print the processor count available to the current process. |
| [numfmt](buildins/numfmt/README.md) | Format numeric input with decimal or binary unit suffixes. |
| [objcopy](buildins/objcopy/README.md) | Copy ELF files and extract section contents as raw binary files. |
| [objdump](buildins/objdump/README.md) | Display ELF file metadata, section headers, and raw section contents. |
| [od](buildins/od/README.md) | Inspect binary input as hexadecimal, octal, decimal or character values. |
| [parallel](buildins/parallel/README.md) | Run local shell jobs concurrently with grouped output. |
| [parsu](packages/parsu/README.md) | Simple XML parser with combinators |
| [paste](buildins/paste/README.md) | Merge lines from one or more files. |
| [patch](buildins/patch/README.md) | Apply unified diffs to text files. |
| [patchelf](buildins/patchelf/README.md) | Inspect ELF dynamic dependencies and remove embedded runtime search paths. |
| [pathchk](buildins/pathchk/README.md) | Check pathnames for portability and filesystem limits. |
| [pgrep](buildins/pgrep/README.md) | Find Linux process IDs by name, argument vector or parent process. |
| [pidof](buildins/pidof/README.md) | Find Linux process IDs by executable name. |
| [pkg-config](buildins/pkg-config/README.md) | Query compiler flags, linker flags, variables, and installed package versions. |
| [pmap](buildins/pmap/README.md) | Inspect Linux process memory mappings and their resident sizes. |
| [pr](buildins/pr/README.md) | Paginate single-column text for printing. |
| [printenv](buildins/printenv/README.md) | Print environment variable values or the complete environment. |
| [printf](buildins/printf/README.md) | Write formatted byte strings and integer values. |
| [prlimit](buildins/prlimit/README.md) | Report soft and hard Linux process resource limits. |
| [ps](buildins/ps/README.md) | Print selected Linux process IDs, names and resource usage as a table. |
| [pstree](buildins/pstree/README.md) | Print Linux process parent and child relationships as a tree. |
| [pv](buildins/pv/README.md) | Copy a stream while reporting its progress. |
| [pwd](buildins/pwd/README.md) | pwd prints the current working directory as an absolute path. |
| [pwdx](buildins/pwdx/README.md) | Show the working directories of Linux processes. |
| [ranlib](buildins/ranlib/README.md) | Build a GNU Unix archive symbol index for ELF object members. |
| [readelf](buildins/readelf/README.md) | Inspect ELF file headers, section bytes, and string tables. |
| [readlink](buildins/readlink/README.md) | Print the stored target of a symbolic link or resolve its physical path. |
| [realpath](buildins/realpath/README.md) | Resolve physical absolute paths, including a missing final component. |
| [rev](buildins/rev/README.md) | Reverse Unicode characters within each input record. |
| [rg](buildins/rg/README.md) | Search source files with regular expressions and repository ignore rules. |
| [rm](buildins/rm/README.md) | Remove files, symlinks, and directory trees. |
| [rmdir](buildins/rmdir/README.md) | Remove empty directories and optionally their empty parents. |
| [rsync](buildins/rsync/README.md) | Synchronize regular files and directories between local paths. |
| [sd](buildins/sd/README.md) | Replace text using regular expressions or literal strings. |
| [sed](buildins/sed/README.md) | Edit byte streams with addressed commands and substitutions. |
| [seq](buildins/seq/README.md) | Print a fixed-point numeric sequence. |
| [setfacl](buildins/setfacl/README.md) | Modify POSIX access and default ACLs. |
| [setfattr](buildins/setfattr/README.md) | Set or remove extended attributes on files. |
| [setsid](buildins/setsid/README.md) | Run a command in a new session. |
| [sha224sum](buildins/sha224sum/README.md) | Compute and verify SHA-224 checksums. |
| [sha256sum](buildins/sha256sum/README.md) | Compute and verify SHA-256 checksums. |
| [sha384sum](buildins/sha384sum/README.md) | Compute and verify SHA-384 checksums. |
| [sha512sum](buildins/sha512sum/README.md) | Compute and verify SHA-512 checksums. |
| [shish](packages/shish/README.md) | Sanctuary shell |
| [shuf](buildins/shuf/README.md) | Shuffle records or sample an integer range. |
| [size](buildins/size/README.md) | Report text, data, and BSS sizes for ELF object files. |
| [sleep](buildins/sleep/README.md) | Pause for the sum of one or more durations. |
| [sort](buildins/sort/README.md) | Sort records by byte value. |
| [split](buildins/split/README.md) | Divide a file into numbered or alphabetic pieces. |
| [sponge](buildins/sponge/README.md) | Read all input before writing to a file or standard output. |
| [stat](buildins/stat/README.md) | Inspect Unix file metadata or select fields for scripts. |
| [strings](buildins/strings/README.md) | Extract printable ASCII runs and their offsets from raw files. |
| [strip](buildins/strip/README.md) | Remove debug metadata and static symbols from ELF build outputs. |
| [sum](buildins/sum/README.md) | Compute historical BSD and System V checksums. |
| [sync](buildins/sync/README.md) | Flush pending filesystem writes for the system or selected files. |
| [tac](buildins/tac/README.md) | Write records from each input in reverse order. |
| [tail](buildins/tail/README.md) | tail prints the end of files or stdin, or their contents starting at a chosen line or byte. |
| [tar](buildins/tar/README.md) | Create, list, and extract tar or gzip-compressed tar archives. |
| [taskset](buildins/taskset/README.md) | Inspect the Linux CPU affinity of a task. |
| [tee](buildins/tee/README.md) | Copy standard input to standard output and files. |
| [test](buildins/test/README.md) | Evaluate file, string and integer conditions for shell scripts. |
| [time](buildins/time/README.md) | Measure elapsed time and resource usage of a child command. |
| [timeout](buildins/timeout/README.md) | Run a command with a deadline and optional kill grace period. |
| [touch](buildins/touch/README.md) | touch creates missing files and sets file modification times. |
| [tput](buildins/tput/README.md) | Query terminal capabilities and expand control sequences. |
| [tr](buildins/tr/README.md) | Translate, delete, or squeeze bytes in a stream. |
| [tree](buildins/tree/README.md) | Display a sorted directory tree with depth limits and filename filters. |
| [true](buildins/true/README.md) | true exits with status 0 and produces no output. |
| [truncate](buildins/truncate/README.md) | Shrink or extend files to a specified or relative length. |
| [ts](buildins/ts/README.md) | Timestamp lines as they arrive on standard input. |
| [tsort](buildins/tsort/README.md) | Order dependency pairs topologically. |
| [tty](buildins/tty/README.md) | Print the terminal device connected to standard input. |
| [uname](buildins/uname/README.md) | Print selected kernel and machine information. |
| [unexpand](buildins/unexpand/README.md) | Compress blank runs into tabs at configurable tab stops. |
| [uniq](buildins/uniq/README.md) | uniq collapses consecutive runs of matching text lines. |
| [unix2dos](buildins/unix2dos/README.md) | Convert text to DOS line endings. |
| [unlink](buildins/unlink/README.md) | Remove one directory entry. |
| [uptime](buildins/uptime/README.md) | Report Linux uptime, boot time, sessions and load averages. |
| [users](buildins/users/README.md) | List active login names in sorted order. |
| [utmpdump](buildins/utmpdump/README.md) | Display the fields of binary system login records. |
| [vmstat](buildins/vmstat/README.md) | Report Linux virtual memory, scheduler, I/O and CPU counters. |
| [wc](buildins/wc/README.md) | wc counts lines, words, characters, and bytes in UTF-8 text. |
| [which](buildins/which/README.md) | Find executable files in PATH. |
| [who](buildins/who/README.md) | List active terminal sessions from a login database. |
| [whoami](buildins/whoami/README.md) | Print the account name of the effective user. |
| [xargs](buildins/xargs/README.md) | Build bounded command argument lists from an input stream. |
| [xmllint](buildins/xmllint/README.md) | Check local XML documents and evaluate scalar XPath queries. |
| [xxd](buildins/xxd/README.md) | Create and reverse hexadecimal or binary dumps. |
| [yes](buildins/yes/README.md) | Repeatedly print a line until the output closes. |
| [yq](buildins/yq/README.md) | Query YAML documents with Sanctuary's jq-style filter engine. |
| [zipinfo](buildins/zipinfo/README.md) | Inspect ZIP central-directory names, permissions, compression and sizes. |

<!-- END generated CLI index -->

## Development tools

| Project                                          | Purpose                                                                            |
| ------------------------------------------------ | ---------------------------------------------------------------------------------- |
| [sdev](tools/sanctuary-dev/README.md)            | Launch development tools from the active checkout                                  |
| [cli-record](tools/cli-record/README.md)         | Record selected CLI demos in a disposable browser playground                       |
| [local-dev](tools/local-dev/README.md)           | Build and manage a worktree’s local playground stack                               |
| [cli-bench](tools/cli-bench/README.md)           | Run per-CLI benchmark suites with Biggie and hyperfine                             |
| [cli-check](tools/cli-check/README.md)           | Check CLI package boundaries, tests, documentation, and benchmark coverage         |
| [cli-playground](tools/cli-playground/README.md) | Try Rust CLIs in a browser terminal with disposable files and a preview URL per PR |

## Shared libraries

| Project                            | Purpose                                            |
| ---------------------------------- | -------------------------------------------------- |
| [cli-log](utils/cli-log/README.md) | Shared structured file logging and error reporting |
| [cli-schema](utils/cli-schema/README.md) | Export a CLI's parser for the playground |
| [cli-testing](tools/cli-testing/docs/testing.md) | Shared CLI test setup and byte fixture loading |

## Find your way around

The [architecture overview](docs/architecture.md) explains how commands, the playground,
and Boxie fit together. The [platform direction](docs/platform-direction.md)
explains the CLI harness priorities and the longer-term goals for shell execution.
The [threat model](docs/thread-model.md) describes security boundaries.

Use the [operator dashboards](infra/docs/observability.md) to inspect production requests and workflows.

| Directory   | Contents                                              |
| ----------- | ----------------------------------------------------- |
| `buildins/` | Small standalone Rust CLIs                            |
| `packages/` | Larger applications and Boxie                         |
| `utils/`    | Shared Rust libraries                                 |
| `tools/`    | Repository checks, benchmarks, and browser playground |
| `infra/`    | Host provisioning and service composition             |

## Make a change

The [CLI development guide](docs/cli-development.md) covers package layout,
test fixtures, local checks and browser recordings for pull requests.
The [documentation site guide](tools/docs-site/README.md) explains how to
preview changes to a manual.
Deployment instructions live in the [shared-host guide](infra/README.md).
See [dependency maintenance](docs/dependency-updates.md) for automated coverage
and pins that need manual updates.

Licensed under [Apache-2.0](LICENSE). Preserve tutorial credits in package READMEs.
