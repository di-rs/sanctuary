use cli_testing::{TestContext, cli_test};
use std::{io, process::Command};

fn reference(args: &[&str]) -> io::Result<Vec<u8>> {
    let output = Command::new("/usr/bin/whoami").args(args).output()?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(io::Error::other(String::from_utf8_lossy(&output.stderr)))
    }
}

#[cli_test]
fn readme_example(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = cx.workspace()?;
    workspace
        .readme_cmd()?
        .assert()
        .success()
        .stdout(reference(&[])?)
        .stderr("");
    Ok(())
}

#[cli_test]
fn ignores_spoofed_login_names(cx: &TestContext) -> std::io::Result<()> {
    cx.cmd()
        .env("USER", "untrusted")
        .env("LOGNAME", "untrusted")
        .assert()
        .success()
        .stdout(reference(&[])?);
    cx.cmd().arg("extra").assert().code(2).stdout("");
    Ok(())
}
