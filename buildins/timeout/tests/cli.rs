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
fn forwards_the_configured_external_signal(cx: &TestContext) {
    for signal in [
        String::from("USR1"),
        signal_hook::consts::signal::SIGUSR1.to_string(),
    ] {
        cx.cmd()
            .args([
                "-s",
                &signal,
                "0",
                "python3",
                "-c",
                "import os, signal, sys, time; signal.signal(signal.SIGUSR1, lambda *_: os._exit(37)); os.kill(os.getppid(), signal.SIGUSR1); time.sleep(0.5); sys.exit(42)",
            ])
            .assert()
            .code(37)
            .stdout("")
            .stderr("");
    }
}

#[cli_test]
fn external_alarm_triggers_the_configured_deadline(cx: &TestContext) {
    for (flags, code) in [(Vec::new(), 124), (vec!["--preserve-status"], 37)] {
        cx.cmd()
            .args(flags)
            .args(["-s", "USR1", "0", "python3", "-c", "import os, signal, sys, time; signal.signal(signal.SIGUSR1, lambda *_: os._exit(37)); os.kill(os.getppid(), signal.SIGALRM); time.sleep(0.5); sys.exit(42)"])
            .assert()
            .code(code)
            .stdout("")
            .stderr("");
    }
}

#[cli_test]
fn external_termination_reaches_a_stopped_command(cx: &TestContext) -> std::io::Result<()> {
    let status = std::process::Command::new("python3")
        .args([
            "-c",
            r#"
import os, signal, subprocess, sys, time
from pathlib import Path

child = "trap 'exit 37' TERM; echo $$; kill -STOP $$; exit 42"
with subprocess.Popen([sys.argv[1], "0", "/bin/sh", "-c", child],
                      stdout=subprocess.PIPE, start_new_session=True) as monitor:
    pid = int(monitor.stdout.readline())
    try:
        deadline = time.monotonic() + 5
        while time.monotonic() < deadline:
            if sys.platform == "linux":
                lines = Path(f"/proc/{pid}/status").read_text().splitlines()
                state = next(line for line in lines if line.startswith("State:")).split()[1]
            else:
                state = subprocess.check_output(["ps", "-o", "stat=", "-p", str(pid)], text=True).strip()
            if state.startswith("T"):
                break
            time.sleep(0.01)
        else:
            raise RuntimeError("child did not stop")
        monitor.terminate()
        if monitor.wait(timeout=5) != 37:
            raise RuntimeError("child did not handle TERM")
    finally:
        if monitor.poll() is None:
            os.kill(pid, signal.SIGKILL)
            monitor.kill()
"#,
        ])
        .arg(cx.std_command().get_program())
        .status()?;
    if !status.success() {
        return Err(std::io::Error::other("stopped command did not handle TERM"));
    }
    Ok(())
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
    child = """
print("input" + "-ready", flush=True)
print("got:" + input(), flush=True)
print("suspend" + "-ready", flush=True)
print("got:" + input(), flush=True)
"""
    command = shlex.join([sys.argv[1], "0", sys.executable, "-c", child.replace("\n", ";").strip(";")]) + "; echo exit=$?"
    os.write(terminal, command.encode() + b"\n")
    read_until(b"input-ready")
    os.write(terminal, b"ready\n")
    output = read_until(b"suspend-ready")
    if b"got:ready" not in output:
        raise RuntimeError(f"foreground read failed: {output!r}")
    foreground = os.tcgetpgrp(terminal)
    os.write(terminal, b"\x1a")  # Ctrl-Z
    read_until(b"timeout-test> ")
    os.write(terminal, b"fg; echo exit=$?\n")
    deadline = time.monotonic() + 5
    while os.tcgetpgrp(terminal) != foreground:
        if time.monotonic() >= deadline:
            raise RuntimeError("fg did not return the terminal to the command")
        time.sleep(0.01)
    os.write(terminal, b"again\n")
    output = read_until(b"timeout-test> ")
    if b"got:again" not in output or b"exit=0" not in output:
        raise RuntimeError(f"resumed foreground read failed: {output!r}")

    command = shlex.join([sys.argv[1], "0.4", "/bin/sh", "-c", "kill -STOP $$; exit 42"])
    for _ in range(4):
        os.write(terminal, command.encode() + b"; echo exit=$?\n")
        output = read_until(b"timeout-test> ")
        if b"exit=124" not in output:
            raise RuntimeError(f"stopped child survived its deadline: {output!r}")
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

#[cli_test]
fn regrouped_command_still_receives_both_deadline_signals(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    for (handler, status) in [("SIG_DFL", 124), ("SIG_IGN", 137)] {
        let script = format!(
            "import os, signal, time; os.setpgid(0, os.getpgid(os.getppid())); signal.signal(signal.SIGTERM, signal.{handler}); time.sleep(2); open('leaked', 'w').close()"
        );
        dir.cmd()
            .args(["-k", "0.1", "0.3", "python3", "-c", &script])
            .assert()
            .code(status);
        if dir.path().join("leaked").exists() {
            return Err("regrouped child survived its deadline".into());
        }
    }
    Ok(())
}
