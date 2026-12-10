use cli_testing::{TestContext, cli_test};
use std::fs;

cli_testing::readme_example!(0, "930766865 9\n");

#[cli_test]
fn continues_after_a_member_fails(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = cx.workspace()?;
    fs::write(workspace.path().join("digits"), "123456789")?;
    workspace
        .cmd()
        .args(["missing", "digits"])
        .assert()
        .code(1)
        .stdout("930766865 9 digits\n");
    Ok(())
}
