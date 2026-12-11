use cli_testing::{TestContext, cli_test};
use std::{fs, os::unix::fs::symlink};

cli_testing::readme_example!(0, "task=42\ntask=77\n");

#[cli_test]
fn edits_link_target_and_preserves_other_names(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let file = dir.path().join("data");
    let link = dir.path().join("alias");
    fs::write(&file, b"old\n")?;
    symlink(&file, &link)?;
    dir.cmd()
        .args(["-p", "old", "preview", "alias"])
        .assert()
        .success()
        .stdout("preview\n");
    if fs::read(&file)? != b"old\n" {
        return Err("preview modified the file".into());
    }
    dir.cmd()
        .args(["old", "done", "alias"])
        .assert()
        .success()
        .stdout("");
    if !link.is_symlink() || fs::read(&file)? != b"done\n" {
        return Err("link or edited target differed".into());
    }
    dir.cmd().args(["[", "bad", "data"]).assert().failure();
    if fs::read(file)? != b"done\n" {
        return Err("invalid pattern modified input".into());
    }
    Ok(())
}
