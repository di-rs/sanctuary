cli_testing::readme_example!(0, "user::rw-\ngroup::r--\nother::---\n\n");

use cli_testing::{TestContext, cli_test};
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
};

#[cli_test]
fn prints_numeric_owners_and_selected_permission_classes(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let w = cx.workspace()?;
    let p = w.path().join("sample");
    fs::write(&p, b"")?;
    fs::set_permissions(&p, fs::Permissions::from_mode(0o701))?;
    let meta = fs::metadata(&p)?;
    w.cmd()
        .args(["-n", "sample"])
        .assert()
        .success()
        .stdout(format!(
            "# file: sample\n# owner: {}\n# group: {}\nuser::rwx\ngroup::---\nother::--x\n\n",
            meta.uid(),
            meta.gid()
        ));
    w.cmd()
        .args(["-a", "-c", "sample"])
        .assert()
        .success()
        .stdout("user::rwx\ngroup::---\nother::--x\n\n");
    w.cmd()
        .args(["-c", "-d", "sample"])
        .assert()
        .success()
        .stdout("");
    w.cmd().arg("missing").assert().failure();
    Ok(())
}
