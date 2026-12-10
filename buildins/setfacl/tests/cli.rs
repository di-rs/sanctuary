cli_testing::readme_example!(0, "");
use cli_testing::{TestContext, cli_test};
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
};
#[cli_test]
fn changes_only_requested_entries(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let w = cx.workspace()?;
    let path = w.path().join("sample");
    fs::write(&path, b"")?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o751))?;
    w.cmd()
        .args(["-m", "g::r--,o::---", "sample"])
        .assert()
        .success();
    if fs::metadata(&path)?.mode() & 0o777 != 0o740 {
        return Err("unexpected file mode".into());
    }
    w.cmd()
        .args(["-m", "u::0,o::invalid", "sample"])
        .assert()
        .failure();
    if fs::metadata(&path)?.mode() & 0o777 != 0o740 {
        return Err("unexpected file mode".into());
    }
    Ok(())
}
