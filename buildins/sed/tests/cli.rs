cli_testing::readme_example!(0, "job: ready\njob: done\n");

use cli_testing::{TestContext, cli_test};
use std::{
    fs, io,
    os::unix::fs::{MetadataExt, PermissionsExt, chown},
};

#[cli_test]
fn in_place_edit_preserves_backup_bytes_and_permissions(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let path = dir.path().join("state");
    fs::write(&path, b"status=old\nkeep\n")?;
    if let Err(error) = chown(&path, Some(12345), Some(12346))
        && error.kind() != io::ErrorKind::PermissionDenied
    {
        return Err(error.into());
    }
    fs::set_permissions(&path, fs::Permissions::from_mode(0o6750))?;
    let original = fs::metadata(&path)?;
    dir.cmd()
        .args(["--in-place=.bak", "s/old/new/", "state"])
        .assert()
        .success();
    let backup = dir.path().join("state.bak");
    let edited = fs::metadata(&path)?;
    let saved = fs::metadata(&backup)?;
    if fs::read(path)? != b"status=new\nkeep\n" || fs::read(backup)? != b"status=old\nkeep\n" {
        return Err("in-place edit or backup contents differ".into());
    }
    if saved.ino() != original.ino() {
        return Err("backup did not retain the original inode".into());
    }
    for metadata in [edited, saved] {
        if (metadata.uid(), metadata.gid(), metadata.mode())
            != (original.uid(), original.gid(), original.mode())
        {
            return Err("in-place edit or backup metadata differ".into());
        }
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
