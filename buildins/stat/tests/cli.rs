use cli_testing::{TestContext, cli_test};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
};

cli_testing::readme_example!(0, "sample: 3 bytes\n");

#[cli_test]
fn inspects_link_and_target_permissions(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = cx.workspace()?;
    let target = workspace.path().join("target");
    fs::write(&target, b"abc")?;
    fs::set_permissions(&target, fs::Permissions::from_mode(0o751))?;
    symlink("target", workspace.path().join("link"))?;
    workspace
        .cmd()
        .args(["-c", "%F %s", "link"])
        .assert()
        .code(0)
        .stderr("")
        .stdout("symbolic link 6\n");
    workspace
        .cmd()
        .args(["-L", "-c", "%a %A %F %s", "link"])
        .assert()
        .code(0)
        .stderr("")
        .stdout("751 -rwxr-x--x regular file 3\n");
    Ok(())
}
