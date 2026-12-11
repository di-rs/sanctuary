use cli_testing::{TestContext, cli_test};
#[cli_test]
fn readme_example(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    cx.workspace()?
        .readme_cmd()?
        .assert()
        .code(0)
        .stdout("")
        .stderr("Utmp dump of sessions\n");
    Ok(())
}
