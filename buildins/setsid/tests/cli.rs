use cli_testing::{TestContext, cli_test};
use rustix::process::{Pid, getpgid, getsid};
use std::{
    fs,
    process::Stdio,
    time::{Duration, Instant},
};

cli_testing::readme_example!(0, "ready");

#[cli_test]
fn child_becomes_its_own_session_and_process_group_leader(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let pidfile = dir.path().join("pid");
    let mut child = dir
        .std_command()
        .args([
            "-fw",
            "/bin/sh",
            "-c",
            "printf '%s' \"$$\" >pid; read -r line; exit 23",
        ])
        .stdin(Stdio::piped())
        .spawn()?;
    let start = Instant::now();
    let pid = loop {
        if let Some(pid) = fs::read_to_string(&pidfile)
            .ok()
            .and_then(|s| s.parse::<i32>().ok())
            .and_then(Pid::from_raw)
        {
            break pid;
        }
        if start.elapsed() > Duration::from_secs(5) {
            return Err("session child did not start".into());
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let session = getsid(Some(pid))?;
    let group = getpgid(Some(pid))?;
    drop(child.stdin.take());
    let status = child.wait()?;
    if session != pid || group != pid || status.code() != Some(23) {
        return Err("incorrect process session, group or wait status".into());
    }
    Ok(())
}

#[cli_test]
fn reports_exec_and_terminal_errors(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    dir.cmd()
        .args(["-fw", "missing-setsid-program"])
        .assert()
        .code(127);
    dir.cmd().args(["-c", "/usr/bin/true"]).assert().failure();
    Ok(())
}
