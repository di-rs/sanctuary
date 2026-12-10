use cli_testing::{TestContext, cli_test};
use std::process::Command;

#[cli_test]
fn readme_example(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(target_os = "linux")]
    let reference = Command::new("/usr/bin/nice").output()?;
    #[cfg(not(target_os = "linux"))]
    let reference = Command::new("/usr/bin/python3")
        .args(["-c", "import os; print(os.getpriority(os.PRIO_PROCESS, 0))"])
        .output()?;
    if !reference.status.success() {
        return Err("could not read host niceness".into());
    }
    let dir = cx.workspace()?;
    dir.readme_cmd()?
        .assert()
        .success()
        .stdout(reference.stdout)
        .stderr("");
    Ok(())
}

#[cli_test]
fn forwards_command_arguments_and_status(cx: &TestContext) {
    cx.cmd()
        .args([
            "-n",
            "0",
            "/bin/sh",
            "-c",
            "printf '%s' \"$1\"; exit 39",
            "shell",
            "-n",
        ])
        .assert()
        .code(39)
        .stdout("-n");
    cx.cmd().args(["-n", "1"]).assert().code(125).stdout("");
    cx.cmd()
        .arg("missing-sanctuary-program-14")
        .assert()
        .code(127)
        .stdout("");
    cx.cmd().arg("/").assert().code(126).stdout("");
}

#[cfg(target_os = "linux")]
#[cli_test]
fn adjusted_child_priority_matches_gnu(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let args = ["-n", "2", "/usr/bin/nice"];
    let reference = Command::new("/usr/bin/nice").args(args).output()?;
    if !reference.status.success() {
        return Err("GNU nice could not query child niceness".into());
    }
    cx.cmd()
        .args(args)
        .assert()
        .success()
        .stdout(reference.stdout);
    Ok(())
}
