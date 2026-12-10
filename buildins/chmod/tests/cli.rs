cli_testing::readme_example!(0, "");

use cli_testing::{TestContext, cli_test};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
};

#[cli_test]
fn symbolic_copy_and_conditional_execute_preserve_file_types(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let root = dir.path().join("tree");
    fs::create_dir(&root)?;
    let plain = root.join("plain");
    let exec = root.join("exec");
    let external = dir.path().join("outside");
    for (p, mode) in [(&plain, 0o600), (&exec, 0o710), (&external, 0o600)] {
        fs::write(p, b"data")?;
        fs::set_permissions(p, fs::Permissions::from_mode(mode))?;
    }
    symlink(&external, root.join("link"))?;
    dir.cmd().args(["-R", "g=u,o+X", "tree"]).assert().success();
    if fs::metadata(plain)?.permissions().mode() & 0o777 != 0o660
        || fs::metadata(exec)?.permissions().mode() & 0o777 != 0o771
        || fs::metadata(external)?.permissions().mode() & 0o777 != 0o600
    {
        return Err("permission changes crossed a link or used incorrect class bits".into());
    }
    Ok(())
}

#[cli_test]
fn invalid_mode_preserves_operand(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let file = dir.path().join("data");
    fs::write(&file, b"unchanged")?;
    let before = fs::metadata(&file)?.permissions().mode();
    dir.cmd().args(["u+z", "data"]).assert().failure();
    if fs::metadata(file)?.permissions().mode() != before {
        return Err("invalid input changed permissions".into());
    }
    Ok(())
}

#[cli_test]
fn repeats_symbolic_changes_for_each_explicit_directory(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let tree = dir.path().join("tree");
    fs::create_dir(&tree)?;
    fs::set_permissions(&tree, fs::Permissions::from_mode(0o757))?;
    dir.cmd()
        .args(["-R", "u=g,g=o", "tree", "tree"])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    if fs::metadata(tree)?.permissions().mode() & 0o777 != 0o777 {
        return Err("the second directory operand was skipped".into());
    }
    Ok(())
}
