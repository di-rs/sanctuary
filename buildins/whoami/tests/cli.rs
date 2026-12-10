use cli_testing::{TestContext, cli_test};
use std::path::Path;

const REFERENCE: &str = "/usr/bin/whoami";

#[cli_test]
fn readme_example(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = cx.workspace()?;
    workspace
        .readme_cmd()?
        .assert()
        .success()
        .stdout(cx.reference_stdout(Path::new(REFERENCE), &[])?)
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
        .stdout(cx.reference_stdout(Path::new(REFERENCE), &[])?)
        .stderr("");
    cx.cmd().arg("extra").assert().code(2).stdout("");
    Ok(())
}
