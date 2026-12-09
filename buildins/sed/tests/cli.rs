cli_testing::readme_example!(0, "job: ready\njob: done\n");

use cli_testing::{TestContext, cli_test};
use std::{fs, os::unix::fs::PermissionsExt};

#[cli_test]
fn in_place_edit_preserves_backup_bytes_and_permissions(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let path = dir.path().join("state");
    fs::write(&path, b"status=old\nkeep\n")?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o750))?;
    dir.cmd()
        .args(["--in-place=.bak", "s/old/new/", "state"])
        .assert()
        .success();
    if fs::read(&path)? != b"status=new\nkeep\n"
        || fs::read(dir.path().join("state.bak"))? != b"status=old\nkeep\n"
        || fs::metadata(path)?.permissions().mode() & 0o777 != 0o750
    {
        return Err("in-place contents, permissions, or backup differ".into());
    }
    Ok(())
}

#[cli_test]
fn script_arguments_preserve_order_across_sources(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("rules"), b"s/first/second/\n")?;
    dir.cmd()
        .args([
            "-e",
            "s/start/first/",
            "-f",
            "rules",
            "-e",
            "s/second/final/",
        ])
        .write_stdin("start")
        .assert()
        .success()
        .stdout("final");
    Ok(())
}
