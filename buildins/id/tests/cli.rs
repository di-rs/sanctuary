use cli_testing::{TestContext, cli_test};
use std::{io, process::Command};

fn reference(args: &[&str]) -> io::Result<Vec<u8>> {
    let output = Command::new("/usr/bin/id").args(args).output()?;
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
        .stdout(reference(&["-u"])?)
        .stderr("");
    Ok(())
}

#[cli_test]
fn matches_system_queries(cx: &TestContext) -> io::Result<()> {
    let cases: &[&[&str]] = &[
        &["-u"],
        &["-un"],
        &["-g"],
        &["-gr"],
        &["-G"],
        &["-Gn"],
        &["-u", "root"],
        &["-g", "0"],
    ];
    for &args in cases {
        cx.cmd()
            .args(args)
            .assert()
            .success()
            .stdout(reference(args)?)
            .stderr("");
    }
    Ok(())
}

#[cli_test]
fn unknown_user_and_conflicting_modes_fail(cx: &TestContext) {
    cx.cmd()
        .args(["-u", "sanctuary-missing-user-92815"])
        .assert()
        .code(1)
        .stdout("");
    cx.cmd().args(["-u", "-g"]).assert().code(2).stdout("");
}
