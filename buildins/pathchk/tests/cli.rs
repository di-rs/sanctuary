use cli_testing::{TestContext, cli_test};
use std::fs;

cli_testing::readme_example!(0, "");

#[cli_test]
fn checks_filesystem_structure_only_outside_portable_mode(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let ws = cx.workspace()?;
    fs::write(ws.path().join("ordinary"), b"")?;
    ws.cmd().arg("ordinary/child").assert().code(1).stdout("");
    ws.cmd()
        .args(["-p", "ordinary/child"])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    ws.cmd()
        .arg("new/path")
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    Ok(())
}
