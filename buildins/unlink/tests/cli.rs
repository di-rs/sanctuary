use cli_testing::{TestContext, cli_test};
use std::fs;

#[cfg(unix)]
#[cli_test]
fn readme_example(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    dir.readme_cmd()?.assert().code(0).stdout("").stderr("");
    let work = fs::read_dir(dir.path())?
        .next()
        .transpose()?
        .ok_or("example directory missing")?
        .path();
    if fs::read_dir(work)?.next().is_some() {
        return Err("file still exists after unlink".into());
    }
    Ok(())
}

#[cfg(unix)]
#[cli_test]
fn removes_symlink_and_preserves_target(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let target = dir.path().join("target");
    let link = dir.path().join("-link");
    fs::write(&target, b"keep")?;
    std::os::unix::fs::symlink(&target, &link)?;
    dir.cmd()
        .args(["--", "-link"])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    if fs::symlink_metadata(link).is_ok() || fs::read(target)? != b"keep" {
        return Err("unlink must remove only the symlink".into());
    }
    Ok(())
}

#[cli_test]
fn rejects_a_directory(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let child = dir.path().join("child");
    fs::create_dir(&child)?;
    dir.cmd()
        .arg(&child)
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains("child"));
    if !child.is_dir() {
        return Err("unlink removed a directory".into());
    }
    Ok(())
}
