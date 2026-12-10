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

#[cli_test]
fn recursive_modes_open_and_finish_directories_in_order(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let root = dir.path().join("tree");
    let nested = root.join("nested");
    let file = nested.join("record");
    let outside = dir.path().join("outside");
    fs::create_dir_all(&nested)?;
    fs::write(&file, b"record")?;
    fs::write(&outside, b"outside")?;
    fs::set_permissions(&outside, fs::Permissions::from_mode(0o600))?;
    symlink(&outside, nested.join("link"))?;
    symlink(&root, dir.path().join("operand"))?;
    fs::set_permissions(&nested, fs::Permissions::from_mode(0o000))?;
    dir.cmd().args(["-R", "700", "operand"]).assert().success();
    for path in [&root, &nested, &file] {
        expect_mode(path, 0o700)?;
    }
    dir.cmd().args(["-R", "400", "operand"]).assert().success();
    for path in [&root, &nested] {
        expect_mode(path, 0o400)?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    expect_mode(&file, 0o400)?;
    expect_mode(&outside, 0o600)?;
    Ok(())
}

fn expect_mode(path: &std::path::Path, expected: u32) -> Result<(), Box<dyn std::error::Error>> {
    let actual = fs::metadata(path)?.permissions().mode() & 0o777;
    if actual != expected {
        return Err(format!(
            "{} has mode {actual:o}, expected {expected:o}",
            path.display()
        )
        .into());
    }
    Ok(())
}
