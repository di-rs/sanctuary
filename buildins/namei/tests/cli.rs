use cli_testing::{TestContext, cli_test};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
};
cli_testing::readme_example!(0, "f: /\n d /\n");

#[cli_test]
fn expands_relative_links_at_their_own_level(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let ws = cx.workspace()?;
    fs::create_dir(ws.path().join("dir"))?;
    fs::write(ws.path().join("dir/file"), b"x")?;
    fs::set_permissions(
        ws.path().join("dir/file"),
        fs::Permissions::from_mode(0o640),
    )?;
    symlink("dir", ws.path().join("alias"))?;
    ws.cmd()
        .arg("alias/file")
        .assert()
        .code(0)
        .stdout("f: alias/file\n l alias -> dir\n   d dir\n - file\n")
        .stderr("");
    ws.cmd()
        .args(["-n", "alias/file"])
        .assert()
        .code(0)
        .stdout("f: alias/file\n l alias -> dir\n - file\n")
        .stderr("");
    let result = ws
        .cmd()
        .args(["-l", "dir/file"])
        .assert()
        .code(0)
        .stderr("");
    if !std::str::from_utf8(&result.get_output().stdout)?.contains("-rw-r-----") {
        return Err("missing owner permissions".into());
    }
    Ok(())
}
