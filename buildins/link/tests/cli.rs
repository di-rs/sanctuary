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
    fs::write(work.join("alias"), b"new contents")?;
    if fs::read(work.join("source"))? != b"new contents" {
        return Err("writing the alias must update the source".into());
    }
    Ok(())
}

#[cli_test]
fn refuses_existing_destination(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let source = dir.path().join("source");
    let destination = dir.path().join("taken");
    fs::write(&source, b"source")?;
    fs::write(&destination, b"keep")?;
    dir.cmd()
        .args([source, destination.clone()])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains("taken"));
    if fs::read(destination)? != b"keep" {
        return Err("existing destination was overwritten".into());
    }
    Ok(())
}
