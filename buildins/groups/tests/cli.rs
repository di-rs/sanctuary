use cli_testing::{TestContext, cli_test};
use std::{io, process::Command};

fn reference(args: &[&str]) -> io::Result<Vec<u8>> {
    let output = Command::new("/usr/bin/groups").args(args).output()?;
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
fn continues_after_unknown_account(cx: &TestContext) {
    let outcome = cx
        .cmd()
        .args(["sanctuary-missing-user-92815", "root"])
        .assert()
        .code(1);
    assert!(outcome.get_output().stdout.starts_with(b"root : "));
    assert!(
        String::from_utf8_lossy(&outcome.get_output().stderr)
            .contains("sanctuary-missing-user-92815")
    );
}
