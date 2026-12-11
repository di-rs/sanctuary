use cli_testing::{TestContext, cli_test};
use std::{fs, process::Command};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[cli_test]
fn readme_example(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    dir.readme_cmd()?.assert().success().stdout("").stderr("");
    let output = Command::new("/usr/bin/ar")
        .current_dir(dir.path())
        .args(["p", "bundle.a", "status.txt"])
        .output()?;
    if !output.status.success() || output.stdout != b"ready\n" {
        return Err("native ar did not recover README bytes".into());
    }
    Ok(())
}

#[cli_test]
fn update_and_delete_preserve_prior_data_on_failure(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("long member file.txt"), b"first")?;
    fs::write(dir.path().join("other"), b"other")?;
    cx.cmd()
        .current_dir(dir.path())
        .args(["-rcS", "lib.a", "long member file.txt", "other"])
        .assert()
        .success();
    fs::write(dir.path().join("long member file.txt"), b"new\0\xff")?;
    cx.cmd()
        .current_dir(dir.path())
        .args(["r", "lib.a", "long member file.txt"])
        .assert()
        .success();
    let output = Command::new("/usr/bin/ar")
        .current_dir(dir.path())
        .args(["p", "lib.a", "long member file.txt"])
        .output()?;
    if !output.status.success() || output.stdout != b"new\0\xff" {
        return Err("native ar could not print a replaced extended name".into());
    }
    let snapshot = fs::read(dir.path().join("lib.a"))?;
    for args in [["q", "lib.a", "missing"], ["d", "lib.a", "missing"]] {
        cx.cmd().current_dir(dir.path()).args(args).assert().code(1);
        if fs::read(dir.path().join("lib.a"))? != snapshot {
            return Err("previous archive changed".into());
        }
    }
    cx.cmd()
        .current_dir(dir.path())
        .args(["d", "lib.a", "long member file.txt"])
        .assert()
        .success();
    cx.cmd()
        .current_dir(dir.path())
        .args(["t", "lib.a"])
        .assert()
        .success()
        .stdout("other\n");
    Ok(())
}

#[cli_test]
fn extracts_upstream_archive_without_overwrite(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    let bytes = include_bytes!("inputs/reference.a");
    fs::write(dir.path().join("upstream.a"), bytes)?;
    cx.cmd()
        .current_dir(dir.path())
        .args(["x", "upstream.a"])
        .assert()
        .success();
    let member = dir.path().join("a longer member name.txt");
    if fs::read(&member)? != b"second\n" {
        return Err("unpacked content differs".into());
    }
    fs::write(&member, b"retain")?;
    cx.cmd()
        .current_dir(dir.path())
        .args(["x", "upstream.a", "a longer member name.txt"])
        .assert()
        .code(1);
    if fs::read(&member)? != b"retain" {
        return Err("existing member changed".into());
    }
    fs::write(
        dir.path().join("upstream.a"),
        bytes.get(..bytes.len() / 2).ok_or("invalid fixture")?,
    )?;
    cx.cmd()
        .current_dir(dir.path())
        .args(["t", "upstream.a"])
        .assert()
        .code(1);
    Ok(())
}

#[cli_test]
fn archive_creation_respects_the_child_umask(cx: &TestContext) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let dir = cx.workspace()?;
    fs::write(dir.path().join("input"), b"hello")?;
    for (mask, expected) in [("022", 0o644), ("077", 0o600)] {
        let path = dir.path().join(mask);
        let output = Command::new("/bin/sh")
            .current_dir(dir.path())
            .args(["-c", r#"umask "$1" && exec "$2" rc "$1" input"#, "sh", mask])
            .arg(cx.std_command().get_program())
            .output()?;
        if !output.status.success()
            || !output.stderr.is_empty()
            || !output.stdout.is_empty()
            || fs::metadata(path)?.permissions().mode() & 0o777 != expected
        {
            return Err(format!("archive creation with umask {mask} failed").into());
        }
    }
    Ok(())
}

#[cli_test]
fn keeps_archive_owner_and_group_on_update(cx: &TestContext) -> Result<()> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt, fchown};

    let dir = cx.workspace()?;
    let path = dir.path().join("bundle.a");
    fs::write(dir.path().join("note"), b"first")?;
    dir.cmd().args(["rcS", "bundle.a", "note"]).assert().code(0);
    let archive = fs::File::open(&path)?;
    let meta = archive.metadata()?;
    let groups = Command::new("id").arg("-G").output()?;
    let group = std::str::from_utf8(&groups.stdout)?
        .split_whitespace()
        .filter_map(|s| s.parse::<u32>().ok())
        .find(|&gid| gid != meta.gid())
        .unwrap_or_else(|| if meta.uid() == 0 { 1 } else { meta.gid() });
    fchown(&archive, None, Some(group))?;
    archive.set_permissions(fs::Permissions::from_mode(0o640))?;
    fs::write(dir.path().join("note"), b"second")?;
    dir.cmd()
        .args(["r", "bundle.a", "note"])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    let after = fs::metadata(path)?;
    if (after.uid(), after.gid(), after.mode() & 0o777) != (meta.uid(), group, 0o640) {
        return Err("updated archive changed ownership or permissions".into());
    }
    dir.cmd()
        .args(["p", "bundle.a", "note"])
        .assert()
        .code(0)
        .stdout("second")
        .stderr("");
    Ok(())
}

#[cli_test]
fn archive_updates_apply_the_filesystems_set_id_rules(cx: &TestContext) -> Result<()> {
    use std::os::unix::fs::{FileExt, PermissionsExt};

    let dir = cx.workspace()?;
    let probe = fs::File::create(dir.path().join("probe"))?;
    let path = dir.path().join("shared.a");
    fs::write(dir.path().join("note"), b"payload")?;
    dir.cmd().args(["rcS", "shared.a", "note"]).assert().code(0);
    for mode in [0o4640, 0o2640, 0o2750, 0o6750] {
        let permissions = fs::Permissions::from_mode(mode);
        fs::set_permissions(&path, permissions.clone())?;
        probe.set_permissions(permissions)?;
        probe.write_all_at(b"x", 0)?;
        dir.cmd().args(["r", "shared.a", "note"]).assert().code(0);
        let got = fs::metadata(&path)?.permissions().mode() & 0o7777;
        let expected = probe.metadata()?.permissions().mode() & 0o7777;
        if got != expected {
            return Err(
                format!("archive mode {got:o} differs from a file update {expected:o}").into(),
            );
        }
    }
    Ok(())
}

#[cli_test]
fn updating_a_linked_archive_keeps_the_targets_access(cx: &TestContext) -> Result<()> {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let dir = cx.workspace()?;
    fs::write(dir.path().join("note"), b"before")?;
    dir.cmd().args(["rcS", "target.a", "note"]).assert().code(0);
    let target = dir.path().join("target.a");
    fs::set_permissions(&target, fs::Permissions::from_mode(0o600))?;
    let link = dir.path().join("linked.a");
    symlink("target.a", &link)?;
    fs::write(dir.path().join("note"), b"after")?;
    dir.cmd().args(["r", "linked.a", "note"]).assert().code(0);
    if fs::symlink_metadata(&link)?.is_symlink()
        || fs::metadata(link)?.permissions().mode() & 0o777 != 0o600
    {
        return Err("linked archive did not retain the target’s access".into());
    }
    dir.cmd()
        .args(["p", "target.a", "note"])
        .assert()
        .code(0)
        .stdout("before");
    dir.cmd()
        .args(["p", "linked.a", "note"])
        .assert()
        .code(0)
        .stdout("after");
    let dangling = dir.path().join("dangling.a");
    symlink("absent", &dangling)?;
    dir.cmd()
        .args(["rcS", "dangling.a", "note"])
        .assert()
        .code(1);
    if !fs::symlink_metadata(dangling)?.is_symlink() {
        return Err("failed update replaced a dangling link".into());
    }
    Ok(())
}
