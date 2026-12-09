use cli_testing::{TestContext, cli_test};

cli_testing::readme_example!(0, "/bin/sh\n");

#[cfg(unix)]
#[cli_test]
fn path_order_permissions_and_symlinks(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
    };

    let workspace = cx.workspace()?;
    for directory in ["first", "second", "third"] {
        fs::create_dir(workspace.path().join(directory))?;
    }
    let file = workspace.path().join("first/tool");
    fs::write(&file, "")?;
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600))?;
    symlink("/bin/sh", workspace.path().join("second/tool"))?;
    symlink("/bin/sh", workspace.path().join("third/tool"))?;
    workspace
        .cmd()
        .env("PATH", "first:second:third")
        .arg("tool")
        .assert()
        .code(0)
        .stdout("second/tool\n")
        .stderr("");
    workspace
        .cmd()
        .env("PATH", "first:second:third")
        .args(["-a", "tool"])
        .assert()
        .code(0)
        .stdout("second/tool\nthird/tool\n")
        .stderr("");
    Ok(())
}

#[cli_test]
fn absent_path_still_accepts_explicit_operands(cx: &TestContext) {
    cx.cmd()
        .env_remove("PATH")
        .args(["sh", "/bin/sh"])
        .assert()
        .code(1)
        .stdout("/bin/sh\n")
        .stderr("");
}
