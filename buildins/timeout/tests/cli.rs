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
