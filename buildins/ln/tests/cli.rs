use cli_testing::{TestContext, cli_test};
use std::{
    fs,
    os::unix::fs::{MetadataExt, symlink},
    path::Path,
};

type Result = std::result::Result<(), Box<dyn std::error::Error>>;

#[cli_test]
fn readme_example(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    dir.readme_cmd()?.assert().code(0).stdout("").stderr("");
    if fs::read_link(dir.path().join("latest.csv"))? != Path::new("report.csv") {
        return Err("unexpected filesystem result".into());
    }
    Ok(())
}

#[cli_test]
fn force_is_atomic_on_failure_and_preserves_the_source(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    let original = dir.path().join("source");
    fs::write(&original, b"original")?;
    fs::write(dir.path().join("alias"), b"keep")?;
    dir.cmd()
        .args(["source", "alias"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains("exist"));
    dir.cmd()
        .args(["-f", "missing", "alias"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains("ln:"));
    if fs::read(dir.path().join("alias"))? != b"keep" {
        return Err("unexpected filesystem result".into());
    }
    dir.cmd()
        .args(["-sf", "source", "./source"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains("same file"));
    if fs::read(&original)? != b"original" {
        return Err("unexpected filesystem result".into());
    }
    dir.cmd()
        .args(["-f", "source", "alias"])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    if fs::metadata(original)?.ino() != fs::metadata(dir.path().join("alias"))?.ino() {
        return Err("unexpected filesystem result".into());
    }
    Ok(())
}

#[cli_test]
fn directory_and_symlink_handling(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    fs::create_dir(dir.path().join("dest"))?;
    fs::write(dir.path().join("-source"), b"data")?;
    symlink("-source", dir.path().join("sym"))?;
    dir.cmd()
        .args(["-P", "-t", "dest", "--", "sym", "-source"])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    if !fs::symlink_metadata(dir.path().join("dest/sym"))?.is_symlink() {
        return Err("expected symbolic link".into());
    }
    dir.cmd()
        .args(["-L", "sym", "logical"])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    if fs::read(dir.path().join("logical"))? != b"data" {
        return Err("unexpected filesystem result".into());
    }
    symlink("dest", dir.path().join("shortcut"))?;
    dir.cmd()
        .args(["-sfn", "new", "shortcut"])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    if fs::read_link(dir.path().join("shortcut"))? != Path::new("new") {
        return Err("unexpected filesystem result".into());
    }
    Ok(())
}
