use cli_testing::{TestContext, cli_test};
use std::{fs, os::unix::fs::symlink};

cli_testing::readme_example!(0, "");

#[cli_test]
fn recursive_unlink_never_visits_a_symlink_target(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let root = dir.path();
    fs::create_dir_all(root.join("tree/nested"))?;
    fs::create_dir(root.join("outside"))?;
    fs::write(root.join("outside/marker"), b"keep")?;
    symlink(root.join("outside"), root.join("tree/nested/link"))?;
    symlink(root.join("absent"), root.join("tree/broken"))?;
    dir.cmd().args(["-rf", "tree"]).assert().success();
    if root.join("tree").exists() || fs::read(root.join("outside/marker"))? != b"keep" {
        return Err("recursive removal changed a symlink target".into());
    }
    Ok(())
}

#[cli_test]
fn dot_operands_and_slash_terminated_symlinks_are_preserved(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let root = dir.path();
    fs::create_dir_all(root.join("tree/nested"))?;
    fs::write(root.join("tree/marker"), b"keep")?;
    symlink(root.join("tree"), root.join("link"))?;
    for operand in ["tree/.", "tree/nested/..", "link/"] {
        dir.cmd().args(["-rf", operand]).assert().failure();
    }
    if !root.join("link").is_symlink() || fs::read(root.join("tree/marker"))? != b"keep" {
        return Err("a protected operand was traversed".into());
    }
    Ok(())
}

#[cli_test]
fn force_order_and_interactive_refusal_are_observed(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("file"), b"keep")?;
    dir.cmd()
        .args(["-f", "-i", "file"])
        .write_stdin("n\n")
        .assert()
        .success();
    if !dir.path().join("file").exists() {
        return Err("refusal ignored".into());
    }
    dir.cmd()
        .args(["-i", "-f", "file"])
        .write_stdin("n\n")
        .assert()
        .success();
    if dir.path().join("file").exists() {
        return Err("precedence ignored".into());
    }
    Ok(())
}
