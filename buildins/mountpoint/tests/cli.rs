use cli_testing::{TestContext, cli_test};
use std::{fs, os::unix::fs::symlink};
cli_testing::readme_example!(0, "/ is a mountpoint\n");

#[cli_test]
fn follows_a_link_unless_nofollow_is_requested(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let ws = cx.workspace()?;
    symlink("/", ws.path().join("link"))?;
    fs::write(ws.path().join("file"), b"")?;
    ws.cmd()
        .args(["-q", "link"])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    ws.cmd()
        .args(["--nofollow", "link"])
        .assert()
        .code(32)
        .stdout("link is not a mountpoint\n")
        .stderr("");
    ws.cmd()
        .args(["-q", "file"])
        .assert()
        .code(32)
        .stdout("")
        .stderr("");
    ws.cmd()
        .args(["-q", "absent"])
        .assert()
        .code(1)
        .stdout("")
        .stderr("");
    Ok(())
}
