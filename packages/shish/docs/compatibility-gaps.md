# Known compatibility gaps

These limitations are reproduced in shish. Each entry records the affected
behavior, expected and observed results, workaround, and regression test.
The [compatibility reference](compatibility.md#reading-the-evidence) defines
coverage labels and records the audit environments. Ignored acceptance tests
assert the intended behavior and are not passing support claims.

- [POSIX gaps](#confirmed-posix-gaps)
- [Brush 0.6.0 integration](#brush-060-integration)
- [Multiline input](#multiline-input)
- [Interactive gaps](#interactive-compatibility-gaps)

## Confirmed POSIX gaps

The P02–P04 reproducers use the [audit environment](compatibility.md#reading-the-evidence). Unless noted,
stdout is shown with `\n` for a newline and stderr is empty. The expected status
is 0. The owner identifies the component responsible for the behavior.

### P02: assignments before special builtins

Reference: POSIX §2.9.1 and §2.15. Reproducer:

```sh
shish -c 'unset v; v=kept :; printf "<%s>\n" "$v"'
```

Expected `<kept>\n`; observed `<>\n`, status 0. Subsequent commands lose assigned
shell state. Owner: Brush evaluation. Workaround: `v=kept; :` when that separate
assignment has the intended semantics. Acceptance test:
`posix_special_builtin_assignment_persists` in [audit.rs](../tests/audit.rs),
currently ignored.

### P03: asynchronous process parameter

Reference: POSIX §2.5.2 and §2.9.3. Reproducer:

```sh
shish -c '/bin/sleep 0.01 & printf "<%s>\n" "${!:+set}"; wait'
```

Expected `<set>\n`; observed `<>\n`, status 0. PID-based wait, cancellation, and
ownership scripts cannot identify the launched process through `$!`. Owner:
Brush job tracking; jobs currently use internal asynchronous tasks without a
reliable process ID. Workaround: `wait` without a PID when waiting for all jobs is
acceptable. Acceptance test:
`posix_background_process_parameter_is_set` in [audit.rs](../tests/audit.rs),
currently ignored.

### P04: signal traps

Reference: POSIX §2.12 and `trap`. Reproducer:

```sh
shish -c 'trap "printf caught" TERM; kill -TERM $$; printf done'
```

Expected `caughtdone`, status 0; observed no output and termination by SIGTERM
(signal 15, conventionally status 143 when observed by a parent shell). Owner:
Brush signal/trap dispatch; handler registration does not establish TERM delivery.
EXIT handling works separately. Workaround: delegate signal-sensitive scripts to
a shell with verified handling; do not depend on this trap for cleanup.
Acceptance test: `posix_term_trap_handles_signal` in [audit.rs](../tests/audit.rs),
currently ignored.

### P05: interactive startup files are skipped

Reference: the POSIX `sh` ENV startup requirements. In the snapshot above, launch
`ENV=/absolute/startup shish -i` with a file containing `export MARK=loaded`, then
inspect `$MARK`. POSIX interactive startup would source the file; shish leaves
MARK unset. Owner: intentional shish integration policy (`ProfileLoadBehavior`
and `RcLoadBehavior` are Skip), verified by the PTY test
`startup_policy_skips_interactive_env` in [audit.rs](../tests/audit.rs).
Impact: users must source configuration explicitly. Workaround: `. /absolute/startup`.

### P06 Relative PATH after cd

With the registry release of `brush-core` 0.6.0, an external command search can
resolve `bin`, `.` or an empty `PATH` component against the launch directory
after `cd`. Cached results can also survive the directory change. This can run
a different executable than the script intended in either shell mode.

Run the acceptance test from the repository root.

```sh
cargo test -p shish --test audit relative_path_search_follows_cd_and_subshells -- --ignored --exact
```

On macOS arm64, `PATH=bin:<absolute fallback>:/bin` selected the fallback
six times. The expected sequence was `first`, `second`, `first`, `stable`,
`second`, `stable`. Use absolute `PATH` entries or invoke `./bin/location`
directly. The active `explicit_paths_follow_cd_and_subshells` test covers
the latter workaround in [audit.rs](../tests/audit.rs).

## Brush 0.6.0 integration

The registry releases of Brush core 0.6.0 and Brush builtins 0.3.0 have
these additional differences on macOS arm64.

- Under `umask 000`, the upstream history writer created new files with
  mode `0666` during explicit writes and interactive exit. Shish requests
  `0600` at creation for both paths and preserves existing file modes.
  The tests `history_builtin_creates_private_files` and
  `history_exit_creates_private_file` cover explicit writes, exit and EOF.
- Brush processes a file write before `history -s` or `history -p` in a
  combined invocation. In Shish, `history -s -w target` adds an entry and
  `history -p -w target` prints the word. Both leave the file alone, as in
  Bash 5.3. The test `history_operands_are_never_file_targets_for_print_or_store`
  covers both. Brush lacks history expansion, so Shish rejects `-p` operands
  containing `!` or starting with `^`. Use literal command text instead.
- With a background job running, Brush printed `[1]+Running`. Plain `jobs`
  in Shish separates the marker and state as `[1]+ Running`. Tasks 49 and 50
  check one and two active jobs. Option forms still use Brush formatting.

## Multiline input

The five-second budget was originally tested on macOS 27.0.1 arm64 in default
sh/POSIX mode. The same fixture passes with the system `/bin/sh` (Bash 3.2.57).
On Darwin 27.2.0 arm64, Shish with Brush core 0.6.0 still exceeds the budget.

The stdin adapter clones and reparses the entire pending command after every
line. A multiline quoted assignment containing 20,000 `payload` lines, followed
by `printf done`, exceeds the five-second acceptance budget before producing
output. The same input should finish with status 0, stdout `done`, and empty
stderr. Small multiline commands work; generated loops, here-documents, and
quoted strings can incur quadratic input-processing cost. This is an integration
performance gap, not a POSIX timing violation.

Run the bounded reproducer from the repository root:

```sh
cargo test -p shish --test cli large_multiline_stdin_completes_within_budget -- --ignored --exact
```

As a workaround, save generated code in a script and invoke `shish script.sh`.
Script operands use Brush's script API and avoid the adapter's prefix loop.
The shell preserves stdin for `read` and external programs instead of consuming
the entire stream before execution.

## Interactive compatibility gaps

These are product/Readline behaviors, separate from the POSIX scope. They use the
recorded Darwin 27 arm64 audit environment, with `-i`; Bash mode is stated when
required. Terminal output combines stdout/stderr. Acceptance tests assert the intended behavior and
are ignored because they currently fail.

### C28: command completion does not insert the common prefix

Reference:
[Readline completion commands](https://www.gnu.org/software/bash/manual/html_node/Commands-For-Completion.html).
Put executable files `shish_pick_one` and `shish_pick_two` on an isolated PATH.
In default interactive mode, type `shish_p` and Tab. Expected input:
`shish_pick_`. Observed input: `shish_p`, with both candidates displayed below it.

Owner: Brush's Reedline configuration leaves partial completions disabled and
exposes no setting to enable them. Impact: users must type the shared suffix
themselves. Workaround: cancel and type the complete command, or use the candidate
menu. Task 27 verifies candidate display separately.

Ignored acceptance: `task_28_command_common_prefix` in [audit.rs](../tests/audit.rs).

### C34: filename completion does not insert the common prefix

Reference: Readline completion behavior linked under C28.
Create files `shared_one` and `shared_two`. In default `shish -i`, type
`/bin/cat sha` and Tab. Expected input: `/bin/cat shared_`. Observed input:
`/bin/cat sha`, with both filenames listed.

Owner: Brush's disabled Reedline partial-completion setting (C28). Impact: the
shared filename suffix must be entered manually. Workaround: cancel and type the
full filename without Tab. Ignored acceptance: `task_34_file_common_prefix` in
[audit.rs](../tests/audit.rs).

### C44: programmable completion does not insert the longest common prefix

Reference: Bash/Readline completion references above.
In `shish --bash -i`, run `complete -W 'prefix_one prefix_two' pick`, then type
`pick pre` and Tab. Expected input: `pick prefix_`. Observed input:
`pick pre`, with both programmed candidates listed.

Owner: Brush's disabled Reedline partial-completion setting (C28). Impact: users
must enter the shared suffix themselves. Workaround: cancel and type the full
argument without Tab. Ignored acceptance: `task_44_programmed_common_prefix` in
[audit.rs](../tests/audit.rs).

### J54: job numbers collide after selective reaping

Reference: POSIX §2.11 job-control job IDs must identify jobs unambiguously.
Reproduced with the recorded default interactive sh mode on Darwin:
launch two workers blocked on separate release files, release and `wait %1`,
then launch a third worker while job 2 is still running.

Expected two distinct active job IDs. Observed two entries numbered `[2]`,
one for the surviving worker and one for the new worker. A subsequent jobspec can
select the wrong job. Owner: Brush's job manager assigns `jobs.len() + 1` rather
than an unused ID. Reusing 1 after the entire table is empty works separately.
Workaround: avoid launching additional jobs while a partially reaped table still
contains active jobs; use an external supervisor for reliable job identity.

Acceptance: `task_54_job_number_recycling` in [audit.rs](../tests/audit.rs)
is ignored after reproducing the collision.

### H68: exit persistence ignores overwrite mode

Reference: [Bash history facilities](https://www.gnu.org/software/bash/manual/html_node/Bash-History-Facilities.html),
`histappend` unset means overwrite. In the recorded Darwin/Brush environment with
`--bash -i`, start with `obsolete\n` in HISTFILE, then run:

```sh
shopt -u histappend; history -c; history -s replacement; exit 0
```

Expected `replacement\n`; observed `obsolete\nreplacement\n`. Fresh-file saving
works, but cleared entries remain on disk. Shish keeps Brush's append-only
exit policy for unsaved entries. Run `history -w && unset HISTFILE` before exit
when replacement is required. This also disables the later automatic save.

Acceptance: `task_68_exit_history_overwrite` in [audit.rs](../tests/audit.rs),
ignored after reproducing the failure; fresh-file saving has a passing test.
