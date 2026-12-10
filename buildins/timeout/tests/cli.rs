cli_testing::readme_example!(0, "ready");

use cli_testing::{TestContext, cli_test};
use std::{fs, thread, time::Duration};

#[cli_test]
fn kill_after_stops_the_whole_group_including_a_signal_ignoring_descendant(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let output = dir
        .cmd()
        .args([
            "-k",
            "0.05",
            "0.15",
            "/bin/sh",
            "-c",
            "trap '' TERM; (sleep 0.4; printf leaked > marker) & printf ready; wait",
        ])
        .output()?;
    thread::sleep(Duration::from_millis(420));
    if output.status.code() != Some(137)
        || output.stdout != b"ready"
        || dir.path().join("marker").exists()
    {
        return Err("the process group survived its kill deadline".into());
    }
    Ok(())
}

#[cli_test]
fn missing_and_nonexecutable_commands_have_distinct_exit_statuses(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("data"), "hello")?;
    dir.cmd().args(["1", "./data"]).assert().code(126);
    dir.cmd().args(["1", "./absent"]).assert().code(127);
    Ok(())
}

#[cli_test]
fn external_termination_starts_the_kill_grace_period(cx: &TestContext) {
    cx.cmd()
        .args([
            "-k",
            "0.05",
            "0",
            "/bin/sh",
            "-c",
            "trap '' TERM; kill -TERM \"$PPID\"; exec /bin/sleep 1",
        ])
        .assert()
        .code(137);
    cx.cmd()
        .args([
            "-k",
            "1",
            "0",
            "/bin/sh",
            "-c",
            "trap 'exit 7' TERM; kill -TERM \"$PPID\"; sleep 0.1; exit 42",
        ])
        .assert()
        .code(7);
}

#[cli_test]
fn sigkill_after_timeout_returns_137(cx: &TestContext) {
    cx.cmd()
        .args(["0.1", "/bin/sh", "-c", "trap 'kill -KILL $$' TERM; sleep 1"])
        .assert()
        .code(137);
}

#[cli_test]
fn directly_invoked_terminal_job_reads_input(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let candidate = cx.std_command();
    let status = std::process::Command::new("python3")
        .args([
            "-c",
            r#"
import os, pty, select, shlex, signal, sys, time
pid, terminal = pty.fork()
if pid == 0:
    os.environ["PS1"] = "timeout-test> "
    os.execl("/bin/bash", "bash", "--noprofile", "--norc", "-i")

def read_until(marker):
    received = b""
    deadline = time.monotonic() + 5
    while marker not in received:
        remaining = deadline - time.monotonic()
        if remaining <= 0 or not select.select([terminal], [], [], remaining)[0]:
            raise RuntimeError(f"terminal did not produce {marker!r}: {received!r}")
        data = os.read(terminal, 4096)
        if not data:
            raise RuntimeError("terminal closed early")
        received += data
    return received

try:
    read_until(b"timeout-test> ")
    command = shlex.quote(sys.argv[1]) + """ 2 /bin/sh -c 'printf "%s%s\\n" input -ready; read line && printf "%s:%s\\n" got "$line"'; echo exit=$?"""
    os.write(terminal, command.encode() + b"\n")
    read_until(b"input-ready")
    os.write(terminal, b"ready\n")
    output = read_until(b"timeout-test> ")
    if b"got:ready" not in output or b"exit=0" not in output:
        raise RuntimeError(f"foreground read failed: {output!r}")
finally:
    os.kill(pid, signal.SIGKILL)
    os.close(terminal)
    os.waitpid(pid, 0)
"#,
        ])
        .arg(candidate.get_program())
        .status()?;
    if !status.success() {
        return Err("foreground command could not read from the controlling terminal".into());
    }
    Ok(())
}
