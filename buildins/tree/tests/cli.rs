use cli_testing::{TestContext, cli_test};
use std::{fs, os::unix::fs::symlink};
cli_testing::readme_example!(0, "demo\n|-- notes\n`-- src\n");

#[cli_test]
fn shows_directory_symlinks_without_recursing(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let ws = cx.workspace()?;
    fs::create_dir(ws.path().join("dir"))?;
    symlink("dir", ws.path().join("link"))?;
    ws.cmd()
        .args(["-d", "--charset=ascii", "."])
        .assert()
        .code(0)
        .stderr("")
        .stdout(".\n|-- dir\n`-- link -> dir\n\n3 directories\n");
    Ok(())
}
