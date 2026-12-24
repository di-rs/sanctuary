mod support;

use std::os::unix::fs::PermissionsExt as _;

use assert_fs::prelude::*;
use predicates::prelude::PredicateBooleanExt as _;
use support::command;

#[test]
fn runtime_syntax_error_has_status_two_and_no_effects() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args(["-c", "printf before; )"])
        .assert()
        .code(2)
        .stdout("")
        .stderr("error: -c: syntax error at line 1 col 16\n");
}

#[test]
fn nonexecutable_command_has_status_126() {
    let home = assert_fs::TempDir::new().unwrap();
    home.child("nonexec")
        .write_str("echo should-not-run\n")
        .unwrap();
    command(home.path())
        .args(["-c", "./nonexec"])
        .assert()
        .code(126)
        .stdout("")
        .stderr("error: failed to execute command './nonexec': Permission denied (os error 13)\n");
}

#[test]
fn failed_redirection_does_not_run_the_command() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args(["-c", "printf text > absent/out"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains("failed to redirect to").and(
            predicates::str::ends_with("/absent/out: No such file or directory (os error 2)\n"),
        ));
    home.child("absent").assert(predicates::path::missing());
}

#[test]
fn heredoc_expansion_and_quoted_delimiter() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args(["-c", "v=value; cat <<EOF\n$v\nEOF\ncat <<'EOF'\n$v\nEOF\n"])
        .assert()
        .code(0)
        .stdout("value\n$v\n")
        .stderr("");
}

#[test]
fn exec_replaces_the_subshell_and_preserves_its_status() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let worker = home.child("true");
    worker.write_str(
        "#!/bin/sh\nprintf 'worker:%s\\n' \"$1\"\nprintf 'diagnostic\\n' >&2\nexit 23\n",
    )?;
    std::fs::set_permissions(worker.path(), std::fs::Permissions::from_mode(0o755))?;
    for mode in ["--posix", "--bash"] {
        command(home.path())
            .env("PATH", format!("{}:/usr/bin:/bin", home.path().display()))
            .args([
                mode,
                "-c",
                "(exec > captured; exec -- true argument 2> diagnostic; echo unreachable); \
                 printf 'parent:%s\\n' \"$?\"",
            ])
            .assert()
            .code(0)
            .stdout("parent:23\n")
            .stderr("");
        home.child("captured").assert("worker:argument\n");
        home.child("diagnostic").assert("diagnostic\n");
    }
    Ok(())
}

#[test]
fn failed_exec_exits_noninteractive_shells_unless_execfail_is_set() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    home.child("noexec").write_str("echo unavailable\n")?;
    for mode in ["--posix", "--bash"] {
        for (program, status) in [("missing-exec-operand", 127), ("./noexec", 126)] {
            command(home.path())
                .args([mode, "-c", &format!("exec {program}; echo unreachable")])
                .assert()
                .code(status)
                .stdout("")
                .stderr(predicates::str::contains(program));
        }
    }
    command(home.path())
        .args(["--bash", "-c", "shopt -s execfail; exec missing-exec-operand; echo top:$?; (exec missing-exec-operand; echo unreachable); echo parent:$?"])
        .assert()
        .code(0)
        .stdout("top:127\nparent:127\n")
        .stderr(predicates::str::contains("missing-exec-operand").count(2));
    Ok(())
}

#[test]
fn exec_options_reach_the_external_program_in_a_subshell() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args([
            "--bash",
            "-c",
            "(exec -a worker /bin/sh -c 'echo \"$0\"'; echo unreachable); \
             (exec -c /usr/bin/env; echo unreachable); echo parent",
        ])
        .assert()
        .code(0)
        .stdout("worker\nparent\n")
        .stderr("");
}

#[test]
fn functions_control_flow_and_subshell_state() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path()).args(["-c", "f() { for x in a b; do case $x in a) continue;; b) printf '<%s>\\n' \"$1\";; esac; done; }; v=outer; (v=inner); f \"$v\""])
        .assert().code(0).stdout("<outer>\n").stderr("");
}

#[test]
fn continue_in_a_loop_condition_matches_bash() {
    let home = assert_fs::TempDir::new().unwrap();
    let script = "n=0; while n=$((n+1)); [ $n -lt 3 ] && continue; [ $n -lt 5 ]; do echo $n; done; \
        until continue; do echo body; done; \
        for i in 1 2; do while continue 2; do :; done; echo unreachable; done; echo ended";
    command(home.path())
        .args(["-c", script])
        .assert()
        .code(0)
        .stdout("3\n4\nended\n")
        .stderr("");
}

#[test]
fn exit_trap_preserves_explicit_exit_status() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args(["-c", "trap 'printf trapped' EXIT; exit 7"])
        .assert()
        .code(7)
        .stdout("trapped")
        .stderr("");
}

#[test]
fn pty_session_accepts_input_and_eof() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("/bin/echo pty-ready\n")?;
    terminal.expect("\npty-ready\n")?;
    terminal.send("\x04")?;
    terminal.finish(0)
}

// These acceptance cases intentionally remain ignored until the corresponding
// independently tracked POSIX gap is fixed. They assert the required result,
// never the current defect. See docs/compatibility.md.
#[test]
fn posix_ifs_preserves_empty_fields() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args([
            "-c",
            "IFS=:; v=':a::b:'; set -- $v; printf '<%s>\\n' \"$@\"",
        ])
        .assert()
        .code(0)
        .stdout("<>\n<a>\n<>\n<b>\n")
        .stderr("");
}

#[test]
#[ignore = "P02: Brush discards assignments before special builtins"]
fn posix_special_builtin_assignment_persists() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args(["-c", "unset v; v=kept :; printf '<%s>\\n' \"$v\""])
        .assert()
        .code(0)
        .stdout("<kept>\n")
        .stderr("");
}

#[test]
#[ignore = "P03: Brush does not populate the asynchronous process parameter"]
fn posix_background_process_parameter_is_set() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args([
            "-c",
            "/bin/sleep 0.01 & printf '<%s>\\n' \"${!:+set}\"; wait",
        ])
        .assert()
        .code(0)
        .stdout("<set>\n")
        .stderr("");
}

#[test]
fn pty_guard_cleans_up_descendants() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("/bin/sh -c 'echo $$ > worker.pid; echo worker-ready; sleep 30'\n")?;
    terminal.expect("\nworker-ready")?;
    let pid = std::fs::read_to_string(home.child("worker.pid").path())?
        .trim()
        .parse::<u32>()?;
    drop(terminal);
    let pid = sysinfo::Pid::from_u32(pid);
    let started = std::time::Instant::now();
    loop {
        let mut system = sysinfo::System::new()?;
        system.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
        if system
            .process(pid)
            .is_none_or(|process| process.status() == sysinfo::ProcessStatus::Zombie)
        {
            break;
        }
        anyhow::ensure!(
            started.elapsed() < std::time::Duration::from_secs(2),
            "PTY descendant survived cleanup"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    Ok(())
}

#[test]
#[ignore = "P04: TERM trap does not prevent default signal termination"]
fn posix_term_trap_handles_signal() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args([
            "-c",
            "trap 'printf caught' TERM; kill -TERM $$; printf done",
        ])
        .assert()
        .code(0)
        .stdout("caughtdone")
        .stderr("");
}

#[test]
fn interactive_command_strings_and_scripts_can_run_foreground_programs() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let body = "/bin/sh -c 'echo foreground-ready; exit 23'";
    let script = home.child("foreground.sh");
    script.write_str(body)?;
    for args in [vec!["-i", "-c", body], vec!["-i", script.to_str().unwrap()]] {
        let mut terminal = support::pty::Pty::new(home.path(), &args, &[])?;
        terminal.expect("foreground-ready")?;
        terminal.finish(23)?;
    }
    Ok(())
}

#[test]
fn foreground_interrupt_returns_control_to_shell() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["-i"], &[])?;
    terminal.expect("shish-test> ")?;
    // Without exec, dash can lose an interrupt that arrives while it starts sleep.
    terminal.send("/bin/sh -c 'echo foreground-ready; exec sleep 30'\n")?;
    terminal.expect("\nforeground-ready")?;
    terminal.send("\x03")?;
    terminal.send("exit $?\n")?;
    terminal.finish(130)
}

#[test]
fn startup_policy_skips_interactive_env() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let startup = home.child("startup");
    startup.write_str("export MARK=loaded\n")?;
    let path = startup.path().to_str().unwrap();
    let mut terminal = support::pty::Pty::new(home.path(), &["-i"], &[("ENV", path)])?;
    terminal.expect("shish-test> ")?;
    terminal.send("/usr/bin/printf '<%s>\\n' \"$MARK\"\n")?;
    terminal.expect("\n<>\n")?;
    terminal.send("exit\n")?;
    terminal.finish(0)
}

#[test]
fn pty_input_backpressure_is_bounded() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut pty = support::pty::Pty::new(
        home.path(),
        &["-c", "stty raw -echo; printf ready; sleep 30"],
        &[],
    )?;
    pty.expect("ready")?;
    let started = std::time::Instant::now();
    let error = pty.send(&"x".repeat(1_048_576)).unwrap_err();
    anyhow::ensure!(error.to_string().contains("PTY write did not complete"));
    drop(pty);
    anyhow::ensure!(started.elapsed() < std::time::Duration::from_secs(5));
    Ok(())
}

#[test]
fn pty_cursor_reply_backpressure_is_bounded() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    // A fixed burst fills the input queue with replies on Linux, macOS and gVisor,
    // which queues 128 KiB. The queries must also fit in one 128 KiB argument.
    // A shell loop can emit queries too slowly to reach backpressure before the
    // driver's overall read deadline, especially when process discovery is busy.
    let queries = "\x1b[6n".repeat(24_576);
    let command = format!("stty raw -echo; /usr/bin/printf '%s' '{queries}'; sleep 30");
    let mut pty = support::pty::Pty::new(home.path(), &["-c", &command], &[])?;
    let started = std::time::Instant::now();
    let error = pty.expect("never printed").unwrap_err();
    anyhow::ensure!(
        error.to_string().contains("PTY write did not complete"),
        "{error:#}"
    );
    drop(pty);
    anyhow::ensure!(started.elapsed() < std::time::Duration::from_secs(8));
    Ok(())
}

#[test]
fn bash_extensions_require_explicit_mode() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args(["--posix", "-c", "command -v declare"])
        .assert()
        .code(1)
        .stdout("")
        .stderr("");
    command(home.path())
        .args([
            "--bash",
            "-c",
            "command -v declare; command -v complete; command -v history",
        ])
        .assert()
        .code(0)
        .stdout("declare\ncomplete\nhistory\n")
        .stderr("");
}

#[test]
fn conflicting_shell_modes_are_rejected() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args(["--bash", "--posix", "-c", "true"])
        .assert()
        .code(2)
        .stdout("")
        .stderr(predicates::str::contains("cannot be used with"));
}

#[test]
fn bash_parse_only_has_no_effects() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args([
            "--bash",
            "-n",
            "-c",
            "values=(one two); printf '%s' \"${values[1]}\" > result",
        ])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    home.child("result").assert(predicates::path::missing());
}

#[test]
fn bash_mode_keeps_sanctuary_status_registrations() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path()).args(["--bash", "-c", "help true; help false"])
        .assert().code(0).stdout("true: Sanctuary builtin; ignore arguments and return 0.\nfalse: Sanctuary builtin; ignore arguments and return 1.\n").stderr("");
}

#[test]
fn task_01_prompt_tracks_directory_and_ps1() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    home.child("nested").create_dir_all()?;
    let mut terminal =
        support::pty::Pty::with_prompt(&home.path().canonicalize()?, &[], &[], None)?;
    terminal.expect("~ > ")?;
    terminal.send("cd nested\n")?;
    terminal.expect("nested > ")?;
    terminal.send("PS1='custom> '\n")?;
    terminal.expect("\ncustom> ")?;
    terminal.send("exit\n")?;
    terminal.finish(0)?;
    command(home.path())
        .env("PS1", "must-not-print> ")
        .args(["-c", "printf output"])
        .assert()
        .code(0)
        .stdout("output")
        .stderr("");
    Ok(())
}

#[test]
fn task_02_invalid_command_preserves_repl_execution() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .arg("-s")
        .write_stdin("shish_missing_command\nprintf '%s\\n' \"$?\"\n")
        .assert()
        .code(0)
        .stdout("127\n")
        .stderr("error: command not found: shish_missing_command\n");
}

#[test]
fn task_03_repl_accepts_multiline_commands_and_keeps_state() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("for value in one two; do\n")?;
    terminal.expect("more> ")?;
    terminal.send(" /bin/echo \"$value\"\ndone\n")?;
    terminal.expect("\none\ntwo\n")?;
    terminal.send("printf '<%s>\\n' \"$value\"\n")?;
    terminal.expect("\n<two>\n")?;
    terminal.send("exit\n")?;
    terminal.finish(0)
}

#[test]
fn task_04_exit_stops_execution_and_preserves_status() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args(["-c", "exit 23; printf wrong"])
        .assert()
        .code(23)
        .stdout("")
        .stderr("");
    command(home.path())
        .args(["-c", "false; exit"])
        .assert()
        .code(1)
        .stdout("")
        .stderr("");
}

#[test]
fn task_05_echo_preserves_argument_boundaries() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args(["-c", "echo one '' three; echo"])
        .assert()
        .code(0)
        .stdout("one  three\n\n")
        .stderr("");
    command(home.path())
        .env("PATH", "")
        .args(["--bash", "-c", "echo one '' three; echo"])
        .assert()
        .code(0)
        .stdout("one  three\n\n")
        .stderr("");
}

#[test]
fn task_06_type_classifies_commands() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args(["-c", "type true; type /bin/echo; f() { :; }; type -t f"])
        .assert()
        .code(0)
        .stdout("true is a shell builtin\n/bin/echo is /bin/echo\nfunction\n")
        .stderr("");
    command(home.path())
        .args(["-c", "type shish_missing_type"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains("shish_missing_type"));
}

#[test]
fn posix_command_v_reports_functions() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args(["-c", "f() { :; }; command -v f"])
        .assert()
        .code(0)
        .stdout("f\n")
        .stderr("");
}

#[test]
fn explicit_paths_follow_cd_and_subshells() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    for directory in ["first", "second"] {
        let tool = home.child(directory).child("bin/location");
        tool.write_str(&format!("#!/bin/sh\nprintf '%s\\n' {directory}\n"))?;
        std::fs::set_permissions(tool.path(), std::fs::Permissions::from_mode(0o755))?;
    }
    for mode in ["--posix", "--bash"] {
        command(home.path())
            .env("PATH", "/missing")
            .args([
                mode,
                "-c",
                "cd first && ./bin/location && (cd ../second && ./bin/location) && ./bin/location",
            ])
            .assert()
            .code(0)
            .stdout("first\nsecond\nfirst\n")
            .stderr("");
    }
    Ok(())
}

#[test]
#[ignore = "P06: brush-core 0.6 searches relative PATH entries from the process directory"]
fn relative_path_search_follows_cd_and_subshells() -> anyhow::Result<()> {
    for relative in ["bin", ".", ""] {
        let home = assert_fs::TempDir::new()?;
        home.child("empty").create_dir_all()?;
        for directory in ["first", "second", "stable"] {
            let parent = home.child(directory);
            let tool = if directory == "stable" {
                parent.child("location")
            } else {
                parent.child(relative).child("location")
            };
            tool.write_str(&format!("#!/bin/sh\nprintf '%s\\n' {directory}\n"))?;
            std::fs::set_permissions(tool.path(), std::fs::Permissions::from_mode(0o755))?;
        }
        let stable = home.child("stable");
        for mode in ["--posix", "--bash"] {
            command(home.path())
                .env(
                    "PATH",
                    format!("{relative}:{}:/bin", stable.path().display()),
                )
                .env("PINNED", stable.child("location").path())
                .args([
                    mode,
                    "-c",
                    "cd first && [ -x \"$(command -v location)\" ] && location && \
                     (cd ../second && location) && location && \
                     cd ../empty && location && cd ../second && location && \
                     hash -p \"$PINNED\" location && cd ../first && location",
                ])
                .assert()
                .code(0)
                .stdout("first\nsecond\nfirst\nstable\nsecond\nstable\n")
                .stderr("");
        }
    }
    Ok(())
}

#[test]
fn task_07_path_finds_executable_without_build_directory_discovery() {
    use std::os::unix::fs::PermissionsExt as _;
    let home = assert_fs::TempDir::new().unwrap();
    let tool = home.child("shish_lookup_fixture");
    tool.write_str("#!/bin/sh\nprintf 'found:%s\\n' \"$1\"\n")
        .unwrap();
    std::fs::set_permissions(tool.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
    command(home.path())
        .env("PATH", home.path())
        .args(["-c", "shish_lookup_fixture 'a b'"])
        .assert()
        .code(0)
        .stdout("found:a b\n")
        .stderr("");
    command(home.path())
        .env("PATH", home.path().join("absent"))
        .args(["-c", "shish_lookup_fixture"])
        .assert()
        .code(127)
        .stdout("")
        .stderr("error: command not found: shish_lookup_fixture\n");
}

#[test]
fn task_08_external_program_preserves_arguments_streams_and_status() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args([
            "-c",
            "/bin/sh -c 'printf \"<%s>\\n\" \"$1\"; printf diagnostic >&2; exit 19' name 'a b'",
        ])
        .assert()
        .code(19)
        .stdout("<a b>\n")
        .stderr("diagnostic");
}

#[test]
fn task_09_pwd_reflects_shell_directory() {
    let home = assert_fs::TempDir::new().unwrap();
    home.child("nested").create_dir_all().unwrap();
    let root = home.path().canonicalize().unwrap();
    let expected = format!("{}\n{}\n", root.display(), root.join("nested").display());
    command(&root)
        .args(["-c", "pwd; cd nested; pwd"])
        .assert()
        .code(0)
        .stdout(expected)
        .stderr("");
}

#[test]
fn task_10_cd_accepts_absolute_paths_with_spaces() {
    let home = assert_fs::TempDir::new().unwrap();
    home.child("target space").create_dir_all().unwrap();
    let target = home.child("target space").path().canonicalize().unwrap();
    command(home.path())
        .args(["-c", "cd \"$1\"; pwd", "shish"])
        .arg(&target)
        .assert()
        .code(0)
        .stdout(format!("{}\n", target.display()))
        .stderr("");
}

#[test]
fn task_11_cd_resolves_relative_paths_and_parent_components() {
    let home = assert_fs::TempDir::new().unwrap();
    home.child("one/two").create_dir_all().unwrap();
    let root = home.path().canonicalize().unwrap();
    command(&root)
        .args(["-c", "cd one/two; cd ..; pwd"])
        .assert()
        .code(0)
        .stdout(format!("{}\n", root.join("one").display()))
        .stderr("");
}

#[test]
fn task_12_cd_without_operand_and_tilde_use_home() {
    let home = assert_fs::TempDir::new().unwrap();
    home.child("nested").create_dir_all().unwrap();
    let root = home.path().canonicalize().unwrap();
    command(&root)
        .args(["-c", "cd nested; cd; pwd; cd nested; cd ~; pwd"])
        .assert()
        .code(0)
        .stdout(format!("{}\n{}\n", root.display(), root.display()))
        .stderr("");
}

#[test]
fn task_13_single_quotes() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args([
            "-c",
            "printf '<%s>\\n' 'a b' '' '$HOME \\ * ; &' 'a'\"'\"'b'",
        ])
        .assert()
        .code(0)
        .stdout("<a b>\n<>\n<$HOME \\ * ; &>\n<a'b>\n")
        .stderr("");
}

#[test]
fn task_14_double_quotes() {
    let home = assert_fs::TempDir::new().unwrap();
    home.child("matching-file").touch().unwrap();
    command(home.path())
        .args([
            "-c",
            "v='a b'; empty=; printf '<%s>\\n' \"$v\" \"$empty\" \"*\" \"pre${v}post\"",
        ])
        .assert()
        .code(0)
        .stdout("<a b>\n<>\n<*>\n<prea bpost>\n")
        .stderr("");
}

#[test]
fn task_15_unquoted_backslashes() {
    let home = assert_fs::TempDir::new().unwrap();
    home.child("matching-file").touch().unwrap();
    command(home.path())
        .args(["-c", "printf '<%s>\\n' a\\ b \\$HOME \\* a\\\nb"])
        .assert()
        .code(0)
        .stdout("<a b>\n<$HOME>\n<*>\n<ab>\n")
        .stderr("");
}

#[test]
fn task_16_single_quote_backslashes() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args(["-c", "printf '<%s>\\n' 'a\\b' '\\$HOME' '\\\\' '\\n'"])
        .assert()
        .code(0)
        .stdout("<a\\b>\n<\\$HOME>\n<\\\\>\n<\\n>\n")
        .stderr("");
}

#[test]
fn task_17_double_quote_backslashes() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args([
            "-c",
            "v=ok; printf '<%s>\\n' \"\\\\$v\" \"\\$v\" \"\\q\" \"\\\"\" \"a\\\nb\"",
        ])
        .assert()
        .code(0)
        .stdout("<\\ok>\n<$v>\n<\\q>\n<\">\n<ab>\n")
        .stderr("");
}

#[test]
fn task_18_quoted_executable_path() {
    use std::os::unix::fs::PermissionsExt as _;
    let home = assert_fs::TempDir::new().unwrap();
    let tool = home.child("tool with space");
    tool.write_str("#!/bin/sh\nprintf '<%s>\\n' \"$1\"\n")
        .unwrap();
    std::fs::set_permissions(tool.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
    for script in ["'./tool with space' 'a b'", "\"./tool with space\" 'a b'"] {
        command(home.path())
            .args(["-c", script])
            .assert()
            .code(0)
            .stdout("<a b>\n")
            .stderr("");
    }
}

#[test]
fn task_19_stdout_redirection() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args([
            "-c",
            "printf first-longer-value > out; printf second > out; printf visible",
        ])
        .assert()
        .code(0)
        .stdout("visible")
        .stderr("");
    home.child("out").assert("second");
}

#[test]
fn task_20_stderr_redirection() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path()).args(["-c", "/bin/sh -c 'printf visible; printf first-longer-value >&2' 2> err; /bin/sh -c 'printf second >&2' 2> err"])
        .assert().code(0).stdout("visible").stderr("");
    home.child("err").assert("second");
}

#[test]
fn task_21_stdout_append() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args([
            "-c",
            "printf first > out; printf second >> out; printf new >> created; printf visible",
        ])
        .assert()
        .code(0)
        .stdout("visible")
        .stderr("");
    home.child("out").assert("firstsecond");
    home.child("created").assert("new");
}

#[test]
fn task_22_stderr_append() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path()).args(["-c", "/bin/sh -c 'printf first >&2' 2> err; /bin/sh -c 'printf visible; printf second >&2' 2>> err; /bin/sh -c 'printf new >&2' 2>> created"])
        .assert().code(0).stdout("visible").stderr("");
    home.child("err").assert("firstsecond");
    home.child("created").assert("new");
}

#[test]
fn task_55_two_command_pipeline() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args(["-c", "/bin/sh -c 'printf abc; exit 7' | tr a-z A-Z"])
        .assert()
        .code(0)
        .stdout("ABC")
        .stderr("");
}

#[test]
fn task_56_builtin_pipeline() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path()).args(["-c", "false | true; printf '%s\\n' \"$?\"; true | false; printf '%s\\n' \"$?\"; v=parent; printf child | read v; printf '%s\\n' \"$v\""])
        .assert().code(0).stdout("0\n1\nparent\n").stderr("");
}

#[test]
fn task_57_multi_command_pipeline() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args(["-c", "printf 'alpha\\nbeta\\n' | tr a-z A-Z | sed -n '2p'"])
        .assert()
        .code(0)
        .stdout("BETA\n")
        .stderr("");
}

#[test]
fn task_70_declare() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args([
            "--bash",
            "-c",
            "declare answer='a b'; printf '<%s>\\n' \"$answer\"",
        ])
        .assert()
        .code(0)
        .stdout("<a b>\n")
        .stderr("");
}

#[test]
fn task_71_missing_variable() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args(["--bash", "-c", "declare -p shish_missing_variable"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains("shish_missing_variable"));
}

#[test]
fn task_72_variable_storage() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path()).args(["-c", "v='a b'; printf '<%s>\\n' \"$v\"; export v; /bin/sh -c 'printf \"<%s>\\n\" \"$v\"; v=child'; printf '<%s>\\n' \"$v\""])
        .assert().code(0).stdout("<a b>\n<a b>\n<a b>\n").stderr("");
}

#[test]
fn task_73_variable_names() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args(["--bash", "-c", "declare 'bad-name=value'"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains("bad-name"));
}

#[test]
fn task_74_variable_expansion() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args(["-c", "v='a b'; printf '<%s>\\n' $v \"$v\""])
        .assert()
        .code(0)
        .stdout("<a>\n<b>\n<a b>\n")
        .stderr("");
}

#[test]
#[expect(
    clippy::literal_string_with_formatting_args,
    reason = "Shell parameter operators use braces, not Rust formatting"
)]
fn task_75_braced_expansion() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args([
            "-c",
            "v=value; printf '%s/%s\\n' \"${v}_tail\" \"${shish_unset:-fallback}\"",
        ])
        .assert()
        .code(0)
        .stdout("value_tail/fallback\n")
        .stderr("");
}

#[test]
fn task_76_empty_expansion() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path()).args(["-c", "unset v; empty=; set -- $v \"$v\" $empty \"$empty\"; printf '%s\\n' \"$#\"; printf '<%s>\\n' \"$@\""])
        .assert().code(0).stdout("2\n<>\n<>\n").stderr("");
}

#[test]
fn task_23_builtin_completion() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal =
        support::pty::Pty::new(home.path(), &["-i"], &[("PATH", "/shish-no-tools")])?;
    terminal.expect("shish-test> ")?;
    terminal.send("fals\t")?;
    terminal.expect("shish-test> false ")?;
    terminal.send("\n")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("exit $?\n")?;
    terminal.finish(1)
}

#[test]
fn task_24_completion_arguments() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal =
        support::pty::Pty::new(home.path(), &["-i"], &[("PATH", "/shish-no-tools")])?;
    terminal.expect("shish-test> ")?;
    terminal.send("exi\t")?;
    terminal.expect("shish-test> exit ")?;
    terminal.send("7\n")?;
    terminal.finish(7)
}

#[test]
fn task_26_executable_completion() -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    let home = assert_fs::TempDir::new()?;
    let tool = home.child("shish_fixture_command");
    tool.write_str("#!/bin/sh\nexit 23\n")?;
    std::fs::set_permissions(tool.path(), std::fs::Permissions::from_mode(0o755))?;
    let path = home.path().to_str().unwrap();
    let mut terminal = support::pty::Pty::new(home.path(), &["-i"], &[("PATH", path)])?;
    terminal.expect("shish-test> ")?;
    terminal.send("shish_fixture_c\t")?;
    terminal.expect("shish-test> shish_fixture_command ")?;
    terminal.send("\n")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("exit $?\n")?;
    terminal.finish(23)
}

#[test]
fn task_27_multiple_command_completions() -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    let home = assert_fs::TempDir::new()?;
    for name in ["shish_pick_one", "shish_pick_two"] {
        let tool = home.child(name);
        tool.write_str("#!/bin/sh\nexit 0\n")?;
        std::fs::set_permissions(tool.path(), std::fs::Permissions::from_mode(0o755))?;
    }
    let mut terminal = support::pty::Pty::new(
        home.path(),
        &["-i"],
        &[("PATH", home.path().to_str().unwrap())],
    )?;
    terminal.expect("shish-test> ")?;
    terminal.send("shish_pick_\t")?;
    terminal.expect("shish_pick_one  shish_pick_two")?;
    terminal.send("\x03")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn task_29_file_completion() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    home.child("unique file")
        .write_str("file-completion-ok\n")?;
    let mut terminal = support::pty::Pty::new(home.path(), &["-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("/bin/cat uniq\t")?;
    terminal.expect("shish-test> /bin/cat unique\\ file ")?;
    terminal.send("\n")?;
    terminal.expect("\nfile-completion-ok\n")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn task_30_nested_file_completion() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    home.child("nested/deep").create_dir_all()?;
    home.child("nested/deep/file.txt")
        .write_str("nested-completion-ok\n")?;
    let mut terminal = support::pty::Pty::new(home.path(), &["-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("/bin/cat nested/de\t")?;
    terminal.expect("shish-test> /bin/cat nested/deep/")?;
    terminal.send("fi\t")?;
    terminal.expect("shish-test> /bin/cat nested/deep/file.txt ")?;
    terminal.send("\n")?;
    terminal.expect("\nnested-completion-ok\n")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn task_31_directory_completion() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    home.child("unique_directory").create_dir_all()?;
    let root = home.path().canonicalize()?;
    let mut terminal = support::pty::Pty::new(&root, &["-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("cd uniq\t")?;
    terminal.expect("shish-test> cd unique_directory/")?;
    terminal.send("\n")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("/bin/pwd\n")?;
    terminal.expect(&format!("\n{}\n", root.join("unique_directory").display()))?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn task_33_multiple_file_completions() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    home.child("pick_one").touch()?;
    home.child("pick_two").touch()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("/bin/cat pick_\t")?;
    terminal.expect("pick_one")?;
    terminal.expect("pick_two")?;
    terminal.send("\x03")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn task_35_multiple_argument_completion() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    home.child("first.txt").write_str("first-content\n")?;
    home.child("second.txt").write_str("second-content\n")?;
    let mut terminal = support::pty::Pty::new(home.path(), &["-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("/bin/cat fir\t")?;
    terminal.expect("shish-test> /bin/cat first.txt ")?;
    terminal.send("sec\t")?;
    terminal.expect("shish-test> /bin/cat first.txt second.txt ")?;
    terminal.send("\n")?;
    terminal.expect("\nfirst-content\nsecond-content\n")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn task_25_unmatched_input_can_be_cancelled() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal =
        support::pty::Pty::new(home.path(), &["-i"], &[("PATH", "/shish-no-tools")])?;
    terminal.expect("shish-test> ")?;
    terminal.send("shish_missing_completion\t_suffix")?;
    terminal.expect("shish-test> shish_missing_completion_suffix")?;
    terminal.send("\x03")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn task_25_enter_executes_after_no_completion() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal =
        support::pty::Pty::new(home.path(), &["-i"], &[("PATH", "/shish-no-tools")])?;
    terminal.expect("shish-test> ")?;
    terminal.send("shish_missing_completion\t")?;
    terminal.expect("shish-test> shish_missing_completion")?;
    terminal.send("\n")?;
    terminal.expect("error: command not found: shish_missing_completion")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("exit $?\n")?;
    terminal.finish(127)
}

#[test]
#[ignore = "C28: Brush does not enable Reedline partial completions"]
fn task_28_command_common_prefix() -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    let home = assert_fs::TempDir::new()?;
    for name in ["shish_pick_one", "shish_pick_two"] {
        let tool = home.child(name);
        tool.write_str("#!/bin/sh\nexit 0\n")?;
        std::fs::set_permissions(tool.path(), std::fs::Permissions::from_mode(0o755))?;
    }
    let mut terminal = support::pty::Pty::new(
        home.path(),
        &["-i"],
        &[("PATH", home.path().to_str().unwrap())],
    )?;
    terminal.expect("shish-test> ")?;
    terminal.send("shish_p\t")?;
    terminal.expect_screen_line("shish-test> shish_pick_")?;
    terminal.send("\x03")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn task_36_complete_registration() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args([
            "--bash",
            "-c",
            "complete -W alpha pick; complete -W beta pick; complete -p pick",
        ])
        .assert()
        .code(0)
        .stdout("complete -W 'beta' pick\n")
        .stderr("");
}

#[test]
fn task_37_missing_completion_spec() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args(["--bash", "-c", "complete -p shish_missing_spec"])
        .assert()
        .code(1)
        .stdout("")
        .stderr("complete: shish_missing_spec: no completion specification\n");
}

#[test]
fn task_38_display_completion_spec() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args([
            "--bash",
            "-c",
            "complete -o nospace -W 'alpha beta' pick; complete -p pick",
        ])
        .assert()
        .code(0)
        .stdout("complete -o nospace -W 'alpha beta' pick\n")
        .stderr("");
}

#[test]
fn task_39_single_programmed_completion() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("_pick() { COMPREPLY=(unique_candidate); }; pick() { printf '<%s>\\n' \"$1\"; }; complete -F _pick pick; echo setup-ready\n")?;
    terminal.expect("\nsetup-ready\n")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("pick uni\t")?;
    terminal.expect("shish-test> pick unique_candidate ")?;
    terminal.send("\n")?;
    terminal.expect("\n<unique_candidate>\n")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn task_41_completer_arguments() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("_pick() { printf '<%s>\\n' \"$@\" > completion-args; COMPREPLY=(argument_done); }; complete -F _pick pick; echo setup-ready\n")?;
    terminal.expect("\nsetup-ready\n")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("pick arg\t")?;
    terminal.expect("shish-test> pick argument_done ")?;
    terminal.send("\x03")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)?;
    home.child("completion-args")
        .assert("<pick>\n<arg>\n<pick>\n");
    Ok(())
}

#[test]
fn task_42_completer_environment() -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    let home = assert_fs::TempDir::new()?;
    let helper = home.child("completer");
    helper.write_str("#!/bin/sh\nprintf '%s\\n' \"$COMP_LINE\" \"$COMP_POINT\" \"$SHISH_COMPLETION_CONTEXT\" > completion-env\nprintf 'environment_candidate\\n'\n")?;
    std::fs::set_permissions(helper.path(), std::fs::Permissions::from_mode(0o755))?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send(
        "export SHISH_COMPLETION_CONTEXT=visible; complete -C ./completer pick; echo setup-ready\n",
    )?;
    terminal.expect("\nsetup-ready\n")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("pick env\t")?;
    terminal.expect("shish-test> pick environment_candidate ")?;
    terminal.send("\x03")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)?;
    home.child("completion-env")
        .assert("pick env\n8\nvisible\n");
    Ok(())
}

#[test]
fn task_43_multiple_programmed_completions() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("complete -W 'alpha_candidate beta_candidate' pick; echo setup-ready\n")?;
    terminal.expect("\nsetup-ready\n")?;
    terminal.expect_line("shish-test> ")?;
    // Clear setup text so candidate assertions cannot match the registration command.
    terminal.send("\x0cpick \t")?;
    terminal.expect("shish-test> pick ")?;
    terminal.expect("alpha_candidate")?;
    terminal.expect("beta_candidate")?;
    terminal.send("\x03")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn task_45_unregister_completion() {
    let home = assert_fs::TempDir::new().unwrap();
    command(home.path())
        .args([
            "--bash",
            "-c",
            "complete -W alpha pick; complete -r pick; complete -p pick",
        ])
        .assert()
        .code(1)
        .stdout("")
        .stderr("complete: pick: no completion specification\n");
}

#[test]
fn task_32_missing_file_completion() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("/bin/echo shish_missing_filename\t")?;
    terminal.expect("shish-test> /bin/echo shish_missing_filename")?;
    terminal.send("\n")?;
    terminal.expect("\nshish_missing_filename\n")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)
}

#[test]
#[ignore = "C34: Brush leaves Reedline partial filename completion disabled"]
fn task_34_file_common_prefix() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    home.child("shared_one").touch()?;
    home.child("shared_two").touch()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("/bin/cat sha\t")?;
    terminal.expect("shish-test> /bin/cat shared_")?;
    terminal.send("\x03")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn task_40_empty_programmed_completion() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("_pick() { COMPREPLY=(); }; pick() { printf '<%s>\\n' \"$1\"; }; complete -F _pick pick; echo setup-ready\n")?;
    terminal.expect("\nsetup-ready\n")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("pick untouched\t")?;
    terminal.expect("shish-test> pick untouched")?;
    terminal.send("\n")?;
    terminal.expect("\n<untouched>\n")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)
}

#[test]
#[ignore = "C44: Brush leaves Reedline partial programmable completion disabled"]
fn task_44_programmed_common_prefix() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("complete -W 'prefix_one prefix_two' pick; echo setup-ready\n")?;
    terminal.expect("\nsetup-ready\n")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("pick pre\t")?;
    terminal.expect_screen_line("shish-test> pick prefix_")?;
    terminal.send("\x03")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn task_46_jobs_builtin() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send(
        "PATH=/missing; jobs > jobs.out 2> jobs.err; /usr/bin/printf 'status=%s\\n' \"$?\"\n",
    )?;
    terminal.expect("\nstatus=0\n")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)?;
    home.child("jobs.out").assert("");
    home.child("jobs.err").assert("");
    Ok(())
}

#[test]
fn task_47_background_launch() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    home.child("worker").write_str(
        "while [ ! -e release ]; do /bin/sleep 0.02; done\nprintf finished > result\n",
    )?;
    let mut terminal = support::pty::Pty::new(home.path(), &["-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("/bin/sh worker & echo launched\n")?;
    terminal.expect("\nlaunched\n")?;
    terminal.expect_line("shish-test> ")?;
    home.child("result").assert(predicates::path::missing());
    terminal.send(": > release; wait; echo joined\n")?;
    terminal.expect("\njoined\n")?;
    terminal.expect_line("shish-test> ")?;
    home.child("result").assert("finished");
    terminal.send("exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn task_48_background_output() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    home.child("worker").write_str("while [ ! -e release ]; do /bin/sleep 0.02; done\nprintf 'worker-stdout\\n'\nprintf 'worker-stderr\\n' >&2\n")?;
    let mut terminal = support::pty::Pty::new(home.path(), &["-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("/bin/sh worker & echo launched\n")?;
    terminal.expect("\nlaunched\n")?;
    terminal.expect_line("shish-test> ")?;
    home.child("release").touch()?;
    terminal.expect("worker-stdout")?;
    terminal.expect("worker-stderr")?;
    terminal.send("wait; exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn task_49_list_one_job() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    home.child("worker")
        .write_str("while [ ! -e release ]; do /bin/sleep 0.02; done\n")?;
    let mut terminal = support::pty::Pty::new(home.path(), &["-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("/bin/sh worker & jobs > listing 2> errors; echo listed\n")?;
    terminal.expect("\nlisted\n")?;
    terminal.expect_line("shish-test> ")?;
    let listing = std::fs::read_to_string(home.child("listing").path())?;
    // POSIX leaves the spacing before command text unspecified.
    anyhow::ensure!(
        listing.split_whitespace().collect::<Vec<_>>() == ["[1]+", "Running", "/bin/sh", "worker"],
        "unexpected job listing: {listing:?}"
    );
    home.child("errors").assert("");
    terminal.send(": > release; wait; exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn task_50_list_multiple_jobs() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    home.child("worker")
        .write_str("while [ ! -e release ]; do /bin/sleep 0.02; done\n")?;
    let mut terminal = support::pty::Pty::new(home.path(), &["-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("/bin/sh worker & /bin/sh worker & jobs > listing 2> errors; echo listed\n")?;
    terminal.expect("\nlisted\n")?;
    terminal.expect_line("shish-test> ")?;
    let listing = std::fs::read_to_string(home.child("listing").path())?;
    // Ignore only unspecified alignment whitespace in job descriptions.
    anyhow::ensure!(
        listing.split_whitespace().collect::<Vec<_>>()
            == [
                "[1]-", "Running", "/bin/sh", "worker", "[2]+", "Running", "/bin/sh", "worker"
            ],
        "unexpected job listing: {listing:?}"
    );
    home.child("errors").assert("");
    terminal.send(": > release; wait; exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn task_51_reap_one_job() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    home.child("worker").write_str(
        "while [ ! -e release ]; do /bin/sleep 0.02; done\nprintf finished > result\n",
    )?;
    let mut terminal = support::pty::Pty::new(home.path(), &["-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("/bin/sh worker & echo launched\n")?;
    terminal.expect("\nlaunched\n")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send(": > release; wait %1; echo joined\n")?;
    terminal.expect("\njoined\n")?;
    terminal.expect_line("shish-test> ")?;
    home.child("result").assert("finished");
    terminal.send("jobs > remaining 2> errors; exit $?\n")?;
    terminal.finish(0)?;
    home.child("remaining").assert("");
    home.child("errors").assert("");
    Ok(())
}

#[test]
fn task_52_reap_multiple_jobs() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    home.child("worker").write_str(
        "while [ ! -e release ]; do /bin/sleep 0.02; done\nprintf finished > \"$1\"\n",
    )?;
    let mut terminal = support::pty::Pty::new(home.path(), &["-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("/bin/sh worker one & /bin/sh worker two & echo launched\n")?;
    terminal.expect("\nlaunched\n")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send(": > release; wait; echo joined\n")?;
    terminal.expect("\njoined\n")?;
    terminal.expect_line("shish-test> ")?;
    home.child("one").assert("finished");
    home.child("two").assert("finished");
    terminal.send("jobs > remaining 2> errors; exit $?\n")?;
    terminal.finish(0)?;
    home.child("remaining").assert("");
    home.child("errors").assert("");
    Ok(())
}

#[test]
fn task_53_reap_before_prompt() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("true & /bin/sleep 0.1; echo foreground-finished\n")?;
    terminal.expect("\nforeground-finished\n")?;
    terminal.expect("Done")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("jobs > remaining 2> errors; exit $?\n")?;
    terminal.finish(0)?;
    home.child("remaining").assert("");
    home.child("errors").assert("");
    Ok(())
}

#[test]
#[ignore = "J54: Brush assigns duplicate live job IDs after selective reaping"]
fn task_54_job_number_recycling() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    home.child("worker")
        .write_str("while [ ! -e \"$1\" ]; do /bin/sleep 0.02; done\n")?;
    let mut terminal = support::pty::Pty::new(home.path(), &["-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("/bin/sh worker first & /bin/sh worker second & echo launched\n")?;
    terminal.expect("\nlaunched\n")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send(": > first; wait %1; echo first-reaped\n")?;
    terminal.expect("\nfirst-reaped\n")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("/bin/sh worker third & jobs > listing; echo listed\n")?;
    terminal.expect("\nlisted\n")?;
    terminal.expect_line("shish-test> ")?;
    let listing = std::fs::read_to_string(home.child("listing").path())?;
    let ids: Vec<_> = listing
        .lines()
        .filter_map(|line| line.split(']').next())
        .collect();
    anyhow::ensure!(
        ids.len() == 2 && ids.first() != ids.get(1),
        "job IDs must remain distinct: {listing:?}"
    );
    terminal.send(": > second; : > third; wait; exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn task_54_recycle_after_empty_table() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    home.child("worker")
        .write_str("while [ ! -e release ]; do /bin/sleep 0.02; done\n")?;
    let mut terminal = support::pty::Pty::new(home.path(), &["-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("true & wait; echo emptied\n")?;
    terminal.expect("\nemptied\n")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("/bin/sh worker & jobs > listing; echo listed\n")?;
    terminal.expect("\nlisted\n")?;
    terminal.expect_line("shish-test> ")?;
    let listing = std::fs::read_to_string(home.child("listing").path())?;
    anyhow::ensure!(
        listing.starts_with("[1]+"),
        "expected recycled ID 1: {listing:?}"
    );
    terminal.send(": > release; wait; exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn task_58_history_builtin() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send(
        "PATH=/missing; type -t history; history -c; history > listing 2> errors; exit $?\n",
    )?;
    terminal.expect("\nbuiltin\n")?;
    terminal.finish(0)?;
    home.child("listing").assert("");
    home.child("errors").assert("");
    Ok(())
}

#[test]
fn task_59_history_listing() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("history -c; history -s 'echo first'; history -s 'echo second'; history > listing 2> errors; exit $?\n")?;
    terminal.finish(0)?;
    home.child("listing")
        .assert("    1  echo first\n    2  echo second\n");
    home.child("errors").assert("");
    Ok(())
}

#[test]
fn task_60_history_entry_limits() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("history -c; history -s first; history -s second; history 1 > last; history 0 > zero; history 999 > all 2> errors; exit $?\n")?;
    terminal.finish(0)?;
    home.child("last").assert("    2  second\n");
    home.child("zero").assert("");
    home.child("all").assert("    1  first\n    2  second\n");
    home.child("errors").assert("");
    Ok(())
}

#[test]
fn task_61_history_up_arrow() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("echo history-up\n")?;
    terminal.expect("\nhistory-up\n")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("\x1b[A")?;
    terminal.expect_line("shish-test> echo history-up")?;
    terminal.send("\x03")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn task_62_history_down_arrow() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("echo older-entry\n")?;
    terminal.expect("\nolder-entry\n")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("echo newer-entry\n")?;
    terminal.expect("\nnewer-entry\n")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("\x1b[A\x1b[A")?;
    terminal.expect_line("shish-test> echo older-entry")?;
    terminal.send("\x1b[B")?;
    terminal.expect_line("shish-test> echo newer-entry")?;
    terminal.send("\x1b[B")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn task_63_recalled_execution() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("echo run >> executions\n")?;
    terminal.expect("echo run >> executions")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("\x1b[A")?;
    terminal.expect_line("shish-test> echo run >> executions")?;
    terminal.send("\n")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)?;
    home.child("executions").assert("run\nrun\n");
    Ok(())
}

#[test]
fn history_file_operations_accept_an_option_terminator() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    home.child("sub/-incoming").write_str("restored\n")?;
    command(home.path())
        .env("HISTFILE", "")
        .args([
            "--bash",
            "-i",
            "-c",
            "cd sub && history -r -- -incoming && history -w -- -saved && \
             history -s appended && history -a -- -saved && \
             HISTFILE=-default && history -w -- && unset HISTFILE",
        ])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    home.child("sub/-saved").assert("restored\nappended\n");
    home.child("-saved").assert(predicates::path::missing());
    home.child("sub/-default").assert("restored\nappended\n");
    home.child("-default").assert(predicates::path::missing());
    Ok(())
}

#[test]
fn history_operands_are_never_file_targets_for_print_or_store() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    home.child("target").write_str("keep me\n")?;
    command(home.path())
        .env("HISTFILE", "")
        .args([
            "--bash",
            "-i",
            "-c",
            "history -c && history -s -w target second && history -p -w target && \
             history -as -- -missing && history -wp -- -missing && history",
        ])
        .assert()
        .code(0)
        .stdout("target\n-missing\n    1  target second\n    2  -missing\n")
        .stderr("");
    home.child("target").assert("keep me\n");
    home.child("-missing").assert(predicates::path::missing());
    Ok(())
}

#[test]
fn history_clear_and_file_operations_follow_the_shell_directory() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    home.child("sub/-incoming").write_str("restored\n")?;
    home.child("sub/-saved").write_str("replace me\n")?;
    home.child("sub/-append").write_str("keep me\n")?;
    command(home.path())
        .env("HISTFILE", "")
        .args([
            "--bash",
            "-i",
            "-c",
            "cd sub && history -s obsolete && history -cr -- -incoming && history && \
             history -w -c -- -saved ignored && history && history -s obsolete && \
             HISTFILE=-append && history -ca && history && unset HISTFILE",
        ])
        .assert()
        .code(0)
        .stdout("    1  restored\n")
        .stderr("");
    home.child("sub/-saved").assert("");
    home.child("sub/-append").assert("keep me\n");
    home.child("-saved").assert(predicates::path::missing());
    home.child("-append").assert(predicates::path::missing());
    home.child("sub/ignored")
        .assert(predicates::path::missing());
    Ok(())
}

#[test]
fn task_64_read_history_file() -> anyhow::Result<()> {
    for default_file in [false, true] {
        let home = assert_fs::TempDir::new()?;
        home.child("sub").create_dir_all()?;
        home.child("sub/-incoming history")
            .write_str("echo restored\ntouch must-not-execute\n")?;
        let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
        terminal.expect("shish-test> ")?;
        let read = if default_file {
            "HISTFILE='-incoming history'; history -r"
        } else {
            "history -r './-incoming history'"
        };
        terminal.send(&format!(
            "history -c; cd sub; {read}; history > listing 2> errors; unset HISTFILE; exit $?\n"
        ))?;
        terminal.finish(0)?;
        home.child("sub/listing")
            .assert("    1  echo restored\n    2  touch must-not-execute\n");
        home.child("sub/errors").assert("");
        home.child("sub/must-not-execute")
            .assert(predicates::path::missing());
    }
    Ok(())
}

#[test]
fn task_64_missing_history_file_preserves_entries() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("history -c; history -s kept; history -r absent 2> errors; printf '%s' \"$?\" > status; history > listing; exit 0\n")?;
    terminal.finish(0)?;
    home.child("status").assert("1");
    home.child("listing").assert("    1  kept\n");
    home.child("errors")
        .assert(predicates::str::contains("No such file"));
    Ok(())
}

#[test]
fn task_65_write_history_file() -> anyhow::Result<()> {
    for default_file in [false, true] {
        let home = assert_fs::TempDir::new()?;
        home.child("sub").create_dir_all()?;
        home.child("sub/saved").write_str("obsolete\n")?;
        let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
        terminal.expect("shish-test> ")?;
        let write = if default_file {
            "HISTFILE=saved; history -w"
        } else {
            "history -w saved"
        };
        terminal.send(&format!("history -c; history -s first; history -s second; cd sub; {write} > output 2> errors; printf '%s' \"$?\" > status; unset HISTFILE; exit 0\n"))?;
        terminal.finish(0)?;
        home.child("sub/saved").assert("first\nsecond\n");
        home.child("sub/status").assert("0");
        home.child("sub/output").assert("");
        home.child("sub/errors").assert("");
        home.child("saved").assert(predicates::path::missing());
    }
    Ok(())
}

#[test]
fn history_write_rejects_unknown_options_without_creating_files() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("history -w -Z > output 2> errors; printf '%s' \"$?\" > status; exit 0\n")?;
    terminal.finish(0)?;
    home.child("status").assert("2");
    home.child("output").assert("");
    home.child("errors")
        .assert(predicates::str::contains("invalid option"));
    home.child("-Z").assert(predicates::path::missing());
    Ok(())
}

#[test]
fn history_write_with_clear_keeps_option_semantics() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("history -c; history -s kept; history -w -c > output 2> errors; printf '%s' \"$?\" > status; history > listing; unset HISTFILE; exit 0\n")?;
    terminal.finish(0)?;
    home.child("status").assert("0");
    home.child("output").assert("");
    home.child("errors").assert("");
    home.child("listing").assert("");
    home.child("history").assert("");
    home.child("-c").assert(predicates::path::missing());
    Ok(())
}

#[test]
fn task_66_append_history_file() -> anyhow::Result<()> {
    for default_file in [false, true] {
        let home = assert_fs::TempDir::new()?;
        home.child("sub").create_dir_all()?;
        home.child("sub/saved").write_str("existing\n")?;
        let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
        terminal.expect("shish-test> ")?;
        let append = if default_file {
            "HISTFILE=saved; history -a"
        } else {
            "history -a saved"
        };
        terminal.send(&format!("history -c; history -s first; cd sub; {append}; {append}; history -s second; {append} > output 2> errors; printf '%s' \"$?\" > status; unset HISTFILE; exit 0\n"))?;
        terminal.finish(0)?;
        home.child("sub/saved").assert("existing\nfirst\nsecond\n");
        home.child("sub/status").assert("0");
        home.child("sub/output").assert("");
        home.child("sub/errors").assert("");
        home.child("saved").assert(predicates::path::missing());
    }
    Ok(())
}

#[test]
fn task_67_startup_history() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    home.child("history")
        .write_str("echo startup\ntouch must-not-execute\n")?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("history -d -1; history > listing 2> errors; unset HISTFILE; exit $?\n")?;
    terminal.finish(0)?;
    home.child("listing")
        .assert("    1  echo startup\n    2  touch must-not-execute\n");
    home.child("errors").assert("");
    home.child("must-not-execute")
        .assert(predicates::path::missing());
    Ok(())
}

#[test]
fn task_68_exit_history_write() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("history -c; history -s saved; exit 0\n")?;
    terminal.finish(0)?;
    home.child("history").assert("saved\n");
    Ok(())
}

#[test]
#[ignore = "H68: Brush always appends history at exit, ignoring histappend"]
fn task_68_exit_history_overwrite() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    home.child("history").write_str("obsolete\n")?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("shopt -u histappend; history -c; history -s replacement; exit 0\n")?;
    terminal.finish(0)?;
    home.child("history").assert("replacement\n");
    Ok(())
}

#[test]
fn task_69_exit_history_append() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    home.child("history").write_str("existing\n")?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("shopt -s histappend; history -c; history -s first; history -a; history -s second; exit 0\n")?;
    terminal.finish(0)?;
    home.child("history").assert("existing\nfirst\nsecond\n");
    Ok(())
}

#[test]
fn history_conflicting_operations_keep_brush_validation() -> anyhow::Result<()> {
    for options in ["-r -w", "-w -a", "-a -w", "-cw -a"] {
        let home = assert_fs::TempDir::new()?;
        let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
        terminal.expect("shish-test> ")?;
        terminal.send(&format!(
            "history -c; history -s kept; history {options} > output 2> errors; printf '%s' \"$?\" > status; history > listing; exit 0\n"
        ))?;
        terminal.finish(0)?;
        home.child("status").assert("2");
        home.child("output").assert("");
        home.child("listing").assert("    1  kept\n");
        home.child("errors")
            .assert("history: error: cannot use more than one of -anrw\nusage: history [-canrwps] [-d offset] [args ...]\n");
        home.child("-a").assert(predicates::path::missing());
        home.child("-w").assert(predicates::path::missing());
    }
    Ok(())
}

#[test]
fn history_builtin_creates_private_files() -> anyhow::Result<()> {
    for (options, expected) in [("-w", "saved\n"), ("-a", "saved\n"), ("-cw", "")] {
        let home = assert_fs::TempDir::new()?;
        let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
        terminal.expect_line("shish-test> ")?;
        terminal.send(&format!(
            "unset HISTFILE; umask 000 && history -c && history -s saved && history {options} saved; exit $?\n"
        ))?;
        terminal.finish(0)?;
        let saved = home.child("saved");
        saved.assert(expected);
        let mode = saved.metadata()?.permissions().mode() & 0o777;
        anyhow::ensure!(mode == 0o600, "history {options} created mode {mode:04o}");
    }
    Ok(())
}

#[test]
fn history_exit_creates_private_file() -> anyhow::Result<()> {
    for input in ["exit 0\n", "\x04"] {
        let home = assert_fs::TempDir::new()?;
        let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
        terminal.expect_line("shish-test> ")?;
        terminal.send("umask 000 && history -c && history -s saved && echo ready\n")?;
        terminal.expect("\nready\n")?;
        terminal.expect_line("shish-test> ")?;
        terminal.send(input)?;
        terminal.finish(0)?;
        let saved = home.child("history");
        saved.assert(predicates::str::starts_with("saved\n"));
        let mode = saved.metadata()?.permissions().mode() & 0o777;
        anyhow::ensure!(
            mode == 0o600,
            "{input:?} saved history with mode {mode:04o}"
        );
    }
    Ok(())
}

#[test]
fn history_writes_preserve_existing_file_mode() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    for name in ["overwrite", "append", "history"] {
        let file = home.child(name);
        file.write_str("existing\n")?;
        std::fs::set_permissions(file.path(), std::fs::Permissions::from_mode(0o700))?;
    }
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("umask 000 && history -c && history -s first && history -w overwrite && history -a append && history -s second; exit $?\n")?;
    terminal.finish(0)?;
    for (name, expected) in [
        ("overwrite", "first\n"),
        ("append", "existing\nfirst\n"),
        ("history", "existing\nsecond\n"),
    ] {
        let file = home.child(name);
        file.assert(expected);
        let mode = file.metadata()?.permissions().mode() & 0o777;
        anyhow::ensure!(mode == 0o700, "{name} changed to mode {mode:04o}");
    }
    Ok(())
}

#[test]
fn history_exit_uses_the_final_directory_and_private_mode() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    home.child("sub").create_dir_all()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("umask 000; cd sub; HISTFILE=private; history -c; history -s saved; exit 7\n")?;
    terminal.finish(7)?;
    home.child("private").assert(predicates::path::missing());
    let saved = home.child("sub/private");
    saved.assert("saved\n");
    anyhow::ensure!(saved.metadata()?.permissions().mode() & 0o777 == 0o600);
    Ok(())
}

#[test]
fn history_preserves_imported_timestamps_and_retries_failed_appends() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    home.child("input").write_str("#1700000000\nrestored\n")?;
    command(home.path())
        .env("HISTFILE", "")
        .args(["--bash","-i","-c","HISTTIMEFORMAT=%s; history -cr input && history -w copy && unset HISTTIMEFORMAT && history -s new && ! history -a missing/attempt 2>error && history -a saved && history -a saved"])
        .assert().code(0).stdout("").stderr("");
    home.child("error")
        .assert(predicates::str::contains("No such file"));
    home.child("copy").assert("#1700000000\nrestored\n");
    home.child("saved").assert("new\n");
    Ok(())
}

fn interrupt(command: &str) -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send(&format!("echo star''ted; {command}; touch ran\n"))?;
    terminal.expect("started")?;
    std::thread::sleep(std::time::Duration::from_millis(200));
    terminal.send("\x03")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("echo status-$?\n")?;
    terminal.expect("status-130")?;
    anyhow::ensure!(
        !home.path().join("ran").exists(),
        "{command}: the rest of the line ran"
    );
    terminal.send("exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn interrupt_stops_loops_without_programs() -> anyhow::Result<()> {
    interrupt("while :; do :; done")?;
    interrupt("for ((;;)); do x=1; done")?;
    interrupt("(until false; do :; done)")?;
    interrupt("x=$(while :; do :; done)")?;
    interrupt("while :; do echo y; done | while read -r x; do :; done")
}

#[test]
fn interrupt_stops_everything_after_the_running_program() -> anyhow::Result<()> {
    interrupt("for i in 1 2 3; do /bin/sleep 30; done")?;
    interrupt("f() { /bin/sleep 30; touch ran; }; f")?;
    interrupt("sleep 30 || touch ran")?;
    interrupt("x=$(/bin/sleep 30)")
}

#[test]
fn interrupt_stops_builtins_that_wait() -> anyhow::Result<()> {
    interrupt("while :; do read -r x; done")?;
    interrupt("mkfifo fifo; read -r x <>fifo")?;
    interrupt("sleep 30 & wait")
}

#[test]
fn interrupt_leaves_background_jobs_running() -> anyhow::Result<()> {
    for job in [
        "sleep 1 && touch ran",
        "{ /bin/sleep 1 && touch ran; } | :",
        ": | { /bin/sleep 1 && touch ran; }",
        "/bin/sleep 1 | { /bin/sleep 1 && touch ran; }",
        "f() { /bin/sleep 1 && touch ran; }; f | :",
    ] {
        let home = assert_fs::TempDir::new()?;
        let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
        terminal.expect("shish-test> ")?;
        terminal.send(&format!("{job} & echo star''ted; while :; do :; done\n"))?;
        terminal.expect("started")?;
        std::thread::sleep(std::time::Duration::from_millis(200));
        terminal.send("\x03")?;
        terminal.expect_line("shish-test> ")?;
        terminal.send("while [[ ! -e ran ]]; do :; done; echo was-''running\n")?;
        terminal.expect("was-running")?;
        terminal.send("exit 0\n")?;
        terminal.finish(0)?;
    }
    Ok(())
}

#[test]
fn interrupt_leaves_jobs_started_in_a_pipeline_running() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send("{ { /bin/sleep 1 && touch ran; } & echo star''ted >&2; wait; } | /bin/cat\n")?;
    terminal.expect("started")?;
    std::thread::sleep(std::time::Duration::from_millis(200));
    terminal.send("\x03")?;
    terminal.expect_line("shish-test> ")?;
    terminal.send("while [[ ! -e ran ]]; do :; done; echo was-''running\n")?;
    terminal.expect("was-running")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn interrupt_runs_the_int_trap() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send(
        "trap 'done=1' INT; echo star''ted; while [[ ! $done ]]; do :; done; echo trap''ped\n",
    )?;
    terminal.expect("started")?;
    terminal.send("\x03")?;
    terminal.expect("trapped")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn the_line_continues_after_an_int_trap_ends_a_wait_or_read() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    for (command, after) in [
        ("sleep 30 & wait", "carried-on:130"),
        ("read", "carried-on"),
    ] {
        let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
        terminal.expect("shish-test> ")?;
        terminal.send(&format!(
            "trap 'echo caught' INT; echo star''ted; {command}; echo carr''ied-on:$?\n"
        ))?;
        terminal.expect("started")?;
        std::thread::sleep(std::time::Duration::from_millis(300));
        terminal.send("\x03")?;
        terminal.expect(after)?;
        terminal.send("kill $! 2>/dev/null; exit 0\n")?;
        terminal.finish(0)?;
    }
    Ok(())
}

#[test]
fn ignored_interrupts_do_not_end_wait_or_read() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send(
        "trap '' INT; { sleep 1; echo slept > slept; } & echo star''ted; wait; cat slept; read line; echo \"got:$line\"\n",
    )?;
    terminal.expect("started")?;
    std::thread::sleep(std::time::Duration::from_millis(300));
    terminal.send("\x03")?;
    terminal.expect_screen_line("slept")?;
    std::thread::sleep(std::time::Duration::from_millis(300));
    terminal.send("\x03")?;
    std::thread::sleep(std::time::Duration::from_millis(300));
    terminal.send("typed\n")?;
    terminal.expect("got:typed")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn a_program_that_handles_the_interrupt_does_not_stop_the_line() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send(
        "/bin/bash -c 'trap \"exit 0\" INT; echo star\"\"ted; while :; do :; done'; echo car''ried-on\n",
    )?;
    terminal.expect("started")?;
    terminal.send("\x03")?;
    terminal.expect("carried-on")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn interrupting_a_command_substitution_does_not_run_its_command() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    for (marker, command) in [
        (
            "first",
            "echo ran > \"$(echo fi''rst >&2; while :; do :; done)output\"",
        ),
        (
            "second",
            "X=$(echo se''cond >&2; while :; do :; done) /bin/sh -c 'echo ran > output'",
        ),
        (
            "third",
            "for i in a$(echo th''ird >&2; while :; do :; done); do echo ran > output; done",
        ),
    ] {
        terminal.send(&format!("{command}\n"))?;
        terminal.expect(marker)?;
        terminal.send("\x03")?;
        terminal.expect_line("shish-test> ")?;
    }
    terminal.send("exit 0\n")?;
    terminal.finish(0)?;
    home.child("output").assert(predicates::path::missing());
    Ok(())
}

#[test]
fn break_in_an_int_trap_leaves_only_the_loop() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    for command in [
        "while :; do :; done",
        "sleep 30",
        "f() { sleep 30; echo ret''urned; }; for i in 1; do f; done",
    ] {
        let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
        terminal.expect("shish-test> ")?;
        terminal.send(&format!(
            "trap break INT; echo star''ted; {command}; echo le''ft\n"
        ))?;
        terminal.expect("started")?;
        std::thread::sleep(std::time::Duration::from_millis(300));
        terminal.send("\x03")?;
        terminal.expect("left")?;
        terminal.send("exit 0\n")?;
        terminal.finish(0)?;
    }
    Ok(())
}

#[test]
fn continue_in_an_int_trap_resumes_a_loop_reading_input() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send(
        "trap continue INT; echo star''ted; while read -r x; do echo \"got <$x>\"; done; echo fin''ished\n",
    )?;
    terminal.expect("started")?;
    std::thread::sleep(std::time::Duration::from_millis(300));
    terminal.send("\x03")?;
    std::thread::sleep(std::time::Duration::from_millis(300));
    terminal.send("line\n")?;
    terminal.expect("got <line>")?;
    terminal.send("\x04")?;
    terminal.expect("finished")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn interrupt_stops_programs_with_redirected_input() -> anyhow::Result<()> {
    interrupt("/bin/sleep 30 </dev/null")?;
    interrupt("/bin/sleep 30 </dev/null | /bin/cat")?;
    interrupt("(/bin/sleep 30) <<<text")?;
    interrupt("while :; do /bin/sleep 30 </dev/null; done")
}

#[test]
fn interrupt_reaches_every_stage_of_a_pipeline() -> anyhow::Result<()> {
    interrupt("/bin/sleep 30 | { /bin/sleep 30; }")?;
    interrupt("{ /bin/sleep 30; } | { /bin/sleep 30; }")?;
    interrupt("/bin/sleep 30 | { :; /bin/sleep 30; }")?;
    interrupt("/bin/sleep 30 | while :; do :; done")?;
    interrupt("/bin/true | (/bin/sleep 30)")?;
    interrupt("f() { /bin/sleep 30; }; f | /bin/sleep 30")?;
    interrupt("mkfifo fifo; /bin/true | { read -r x <>fifo; } | /bin/sleep 30")?;
    interrupt("mkfifo fifo; /bin/true | { read -r x <>fifo; }")?;
    interrupt("/bin/true | { /bin/sleep 30 & wait; }")?;
    interrupt("/bin/true | { sleep 30; }")?;
    interrupt("/bin/true | (sleep 30)")?;
    interrupt("/bin/true | command sleep 30")
}

#[test]
fn the_exit_trap_runs_after_an_interrupt() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let commands =
        "trap 'echo cleaned $?; /bin/echo done' EXIT; echo started; /bin/sleep 30; echo resumed";
    let script = home.child("script");
    script.write_str(commands)?;
    let path = script.path().to_str().unwrap();
    for args in [
        &["--bash", "-i", "-c", commands][..],
        &["--bash", "-i", path],
    ] {
        let mut terminal = support::pty::Pty::new(home.path(), args, &[])?;
        terminal.expect("started")?;
        std::thread::sleep(std::time::Duration::from_millis(300));
        terminal.send("\x03")?;
        terminal.expect("cleaned 130")?;
        terminal.expect("done")?;
        terminal.finish(130)?;
    }
    Ok(())
}

#[test]
fn a_subshell_leaves_the_int_trap_to_its_parent() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let mut terminal = support::pty::Pty::new(home.path(), &["--bash", "-i"], &[])?;
    terminal.expect("shish-test> ")?;
    terminal.send(
        "trap 'echo cau''ght' INT; echo \"[$(echo star''ted >&2; while :; do :; done)]\"\n",
    )?;
    terminal.expect("started")?;
    terminal.send("\x03")?;
    terminal.expect("[]")?;
    terminal.expect("caught")?;
    terminal.send("exit 0\n")?;
    terminal.finish(0)
}

#[test]
fn startup_file_utilities_can_read_the_terminal() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let startup = home.child("startup");
    startup.write_str("echo rea''dy; cat /dev/tty > answer; PS1='after> '\n")?;
    let path = startup.path().to_str().unwrap();
    let mut terminal =
        support::pty::Pty::new(home.path(), &["--bash", "-i", "--rcfile", path], &[])?;
    terminal.expect("ready")?;
    terminal.send("typed\n\x04")?;
    terminal.expect("after> ")?;
    terminal.send("exit\n")?;
    terminal.finish(0)?;
    home.child("answer").assert("typed\n");
    Ok(())
}

#[test]
fn exit_in_the_rcfile_ends_the_shell() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let startup = home.child("startup");
    startup.write_str("trap 'echo cleaned' EXIT; exit 42\n")?;
    let path = startup.path().to_str().unwrap();
    for args in [
        &["--bash", "-i", "--rcfile", path][..],
        &["--bash", "-i", "--rcfile", path, "-c", "touch ran"],
    ] {
        let mut terminal = support::pty::Pty::new(home.path(), args, &[])?;
        terminal.expect("cleaned")?;
        terminal.finish(42)?;
    }
    anyhow::ensure!(!home.path().join("ran").exists(), "the command ran");
    Ok(())
}

#[test]
fn rcfile_is_sourced_before_the_first_prompt() -> anyhow::Result<()> {
    let home = assert_fs::TempDir::new()?;
    let startup = home.child("startup");
    startup.write_str("PS1='from-rcfile> '\n")?;
    let path = startup.path().to_str().unwrap();
    let mut terminal =
        support::pty::Pty::new(home.path(), &["--bash", "-i", "--rcfile", path], &[])?;
    terminal.expect("from-rcfile> ")?;
    terminal.send("exit\n")?;
    terminal.finish(0)
}
