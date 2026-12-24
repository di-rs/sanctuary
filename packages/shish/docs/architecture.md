# Shish architecture

Shish is the shell application inside Sanctuary. It runs with the caller's
privileges; sandbox isolation and recovery belong to Boxie.
[Durability](durability.md) explains recovery limits and the Boxie integration.

## Execution flow

The CLI selects command-string, script, stdin, or interactive execution. A private
syntax module handles `-n` without executing commands. The runtime adapter uses
Brush for parsing, expansion, command lookup, shell state, execution, and terminal
editing. Keeping that boundary in one package avoids a second evaluator or an API
that no other component needs yet.

Each shell tracks its own working directory. Explicit paths such as
`./bin/tool` follow `cd` in a subshell. Use absolute entries in `PATH` to
avoid [relative lookup errors](compatibility-gaps.md#p06-relative-path-after-cd).

`exec` replaces the top-level process. A Brush subshell shares that process
with its parent, so Shish starts the external program with the subshell's
descriptors and waits for it. Its exit status ends the subshell and returns
to the parent. With no program, `exec` keeps redirections in the current shell.

Stdin is read without consuming data intended for `read` or external programs.
Interactive input uses a terminal editor. All execution paths preserve command
statuses and delegate shell exit handling to the runtime.

Explicit `--bash` selects Bash behavior for both syntax inspection and execution.
Both modes use the same Sanctuary utilities unless `--system-utilities` skips their
registration and leaves those names to Brush and `PATH`.

## Interrupts

An interactive session sets a flag when it receives SIGINT. The runtime checks
the flag around every pipeline and abandons the line, or runs the `INT` trap.
It also sets the flag when SIGINT terminates a foreground program, because the
terminal signals only that program's process group. Subshells share the flag
and background jobs don't. The [interrupt adapter](../src/interrupt.rs) lets
`read` and `wait` stop while they are blocked.

The checks are a [patch to Brush](../../../vendor/README.md). Scripts and
command strings without a terminal keep Brush's behavior.

## History and builtins

Brush bounds history display counts to the available entries.
History reads and writes resolve paths from the shell directory. Imports enforce
a size limit and never execute entries. Unknown history options are rejected
before file operations.
Appending saves only unsaved entries, so repeated appends do not duplicate them.

## Utility dispatch

The [registration adapter](../src/builtins.rs) installs Sanctuary utilities
after Brush builds each mode's default command set. This replaces overlapping
names such as `echo`, `printf`, `pwd` and `test`. Brush still handles functions,
the `command` builtin and explicit executable paths.

`true` and `false` call their status functions directly. For every other
utility the adapter starts the current Shish executable with the command's
arguments, descriptors, working directory and environment. The child selects a
[compiled entry point](../src/commands.rs) from `argv[0]` before initializing a
shell. Only exact `shish-builtin/NAME` matches in the table select a utility.
The adapter passes arguments directly to the child without shell expansion
a second time. No sibling executables or repository paths are required.

A separate process lets the CLI own standard streams, logging, signal handling
and process exit without changing the parent shell. Each such invocation costs
a process launch, and the Shish binary includes all the utility code. The child
runs with the caller's permissions. Boxie remains responsible for isolation.

## Dependencies and origin

Shish uses [brush-core 0.6.0](https://crates.io/crates/brush-core/0.6.0)
with [one patch](../../../vendor/README.md). The [interactive loop](../src/interactive.rs) uses Brush's
Reedline input backend and runs the same [private history writer](../src/history.rs)
as `history -w` and `history -a`. Opening the destination once with mode `0600`
keeps new files private even under `umask 000`. The writer marks entries as
saved only after a successful append. Shish formats the default `jobs` listing
and delegates options to Brush. See [registry differences](compatibility-gaps.md#brush-060-integration)
and [third-party notices](../THIRD-PARTY-NOTICES.md).

Known limitations live in [known gaps](compatibility-gaps.md). Test evidence
lives in the [compatibility reference](compatibility.md). See the
[README](../README.md) for invocation, startup behavior, and compatibility.

The initial shell was imported from
[di-rs/shish](https://github.com/di-rs/shish/tree/46c41468d4105a238c439aa68b4ff0e3248a964e).
Its original evaluator and lookup of executables in repository build directories
have been replaced.
