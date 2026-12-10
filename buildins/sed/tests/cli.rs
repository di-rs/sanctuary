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

#[cfg(target_os = "linux")]
#[cli_test]
fn in_place_edits_retain_source_access_acls(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    use xattr::FileExt;
    let dir = cx.workspace()?;
    let root = dir.path();
    let access = "system.posix_acl_access";
    let acl = include_bytes!("inputs/access.acl");
    let plain = root.join("plain");
    let named = root.join("named");
    for path in [&plain, &named] {
        fs::write(path, b"old\n")?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o640))?;
    }
    let directory = fs::File::open(root)?;
    if let Err(error) = directory.set_xattr("system.posix_acl_default", acl) {
        if error.kind() == io::ErrorKind::Unsupported {
            return Ok(());
        }
        return Err(error.into());
    }
    fs::File::open(&named)?.set_xattr(access, acl)?;
    dir.cmd()
        .args(["--in-place=.bak", "s/old/new/", "plain", "named"])
        .assert()
        .success();
    for (name, expected) in [("plain", None), ("named", Some(acl.as_slice()))] {
        for suffix in ["", ".bak"] {
            let path = root.join(format!("{name}{suffix}"));
            if fs::File::open(path)?.get_xattr(access)?.as_deref() != expected {
                return Err("edited file or backup has a different access ACL".into());
            }
        }
    }
    Ok(())
}
