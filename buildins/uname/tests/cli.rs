use cli_testing::{TestContext, cli_test};
use std::{io, process::Command};

fn reference(args: &[&str]) -> io::Result<Vec<u8>> {
    let output = Command::new("/usr/bin/uname").args(args).output()?;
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
        .stdout(reference(&["-s"])?)
        .stderr("");
    Ok(())
}

#[cli_test]
fn matches_system_queries(cx: &TestContext) -> io::Result<()> {
    let cases: &[&[&str]] = &[&[], &["-snrvm"], &["-m"], &["-m", "-r"], &["-v"]];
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
fn rejects_operands(cx: &TestContext) {
    cx.cmd().arg("extra").assert().code(2).stdout("");
}
