cli_testing::readme_example!(0, "job=ready\n");

use cli_testing::{TestContext, cli_test};
use std::{
    fs::{self, FileTimes, Permissions},
    os::unix::fs::PermissionsExt,
    time::{Duration, SystemTime},
};

#[cli_test]
fn old_file_preserves_permissions_and_requested_time(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let path = dir.path().join("job");
    fs::write(&path, b"A\r\nB\n")?;
    let mtime = SystemTime::UNIX_EPOCH
        .checked_add(Duration::from_secs(1_600_000_000))
        .ok_or("invalid test time")?;
    fs::set_permissions(&path, Permissions::from_mode(0o751))?;
    fs::File::open(&path)?.set_times(FileTimes::new().set_modified(mtime))?;
    dir.cmd()
        .args(["-q", "-k", "job"])
        .assert()
        .success()
        .stdout("")
        .stderr("");
    let meta = fs::metadata(&path)?;
    if fs::read(&path)? != b"A\nB\n"
        || meta.permissions().mode() & 0o777 != 0o751
        || meta.modified()? != mtime
    {
        return Err("old-file conversion changed metadata or line endings".into());
    }
    Ok(())
}

#[cli_test]
fn new_file_is_separate_and_existing_files_survive_invalid_input(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let src = dir.path().join("input");
    let dest = dir.path().join("result");
    fs::write(&src, b"A\r\nB\n")?;
    dir.cmd()
        .args(["-nq", "input", "result"])
        .assert()
        .success();
    if fs::read(&src)? != b"A\r\nB\n" || fs::read(&dest)? != b"A\nB\n" {
        return Err("new-file conversion altered an operand unexpectedly".into());
    }
    fs::write(&src, b"\xff\xfeA")?;
    dir.cmd().args(["-n", "input", "result"]).assert().failure();
    if fs::read(dest)? != b"A\nB\n" || fs::read(src)? != b"\xff\xfeA" {
        return Err("failed conversion replaced a file".into());
    }
    Ok(())
}
