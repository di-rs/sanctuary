use cli_testing::{TestContext, cli_test};
use std::fs;

cli_testing::readme_example!(0, "cdef");

#[cli_test]
fn seek_overwrites_only_the_requested_region(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let target = dir.path().join("target");
    fs::write(&target, b"abcdefgh")?;
    dir.cmd()
        .args(["of=target", "bs=2", "seek=1", "conv=notrunc", "status=none"])
        .write_stdin("XY")
        .assert()
        .success()
        .stdout("")
        .stderr("");
    if fs::read(&target)? != b"abXYefgh" {
        return Err("unexpected file contents".into());
    }
    dir.cmd()
        .args(["of=target", "bs=2", "seek=2", "count=0", "status=none"])
        .assert()
        .success();
    if fs::read(&target)? != b"abXY" {
        return Err("unexpected file contents".into());
    }
    dir.cmd()
        .args(["if=target", "of=target", "status=none"])
        .assert()
        .code(1);
    if fs::read(&target)? != b"abXY" {
        return Err("unexpected file contents".into());
    }
    Ok(())
}
