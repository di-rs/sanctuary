use cli_testing::{Command, TestContext, cli_test};

#[cli_test]
fn readme_example(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let reference = Command::new("/usr/bin/uname").arg("-m").assert().code(0);
    cx.workspace()?
        .readme_cmd()?
        .assert()
        .code(0)
        .stdout(reference.get_output().stdout.clone())
        .stderr("");
    Ok(())
}

#[cli_test]
fn rejects_operands(cx: &TestContext) {
    cx.cmd().arg("unexpected").assert().code(2).stdout("");
}
