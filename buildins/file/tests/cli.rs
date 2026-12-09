use cli_testing::{TestContext, cli_test};
use std::{fs, os::unix::fs::symlink};
cli_testing::readme_example!(0, "application/json\n");

#[cli_test]
fn identifies_links_without_following_by_default(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let ws = cx.workspace()?;
    fs::write(ws.path().join("target"), b"hello\n")?;
    symlink("target", ws.path().join("link"))?;
    ws.cmd()
        .args(["-b", "--mime-type", "link"])
        .assert()
        .code(0)
        .stderr("")
        .stdout("inode/symlink\n");
    ws.cmd()
        .args(["-L", "-b", "--mime-type", "link"])
        .assert()
        .code(0)
        .stderr("")
        .stdout("text/plain\n");
    ws.cmd().args(["-E", "absent"]).assert().code(1).stdout("");
    Ok(())
}

#[cli_test]
fn long_help_documents_reporting_modes(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let result = cx.cmd().arg("--help").assert().code(0).stderr("");
    if !std::str::from_utf8(&result.get_output().stdout)?.contains("--mime-type") {
        return Err("missing MIME type option".into());
    }
    Ok(())
}
