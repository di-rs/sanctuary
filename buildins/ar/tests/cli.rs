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
