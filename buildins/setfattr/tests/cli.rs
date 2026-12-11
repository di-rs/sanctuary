cli_testing::readme_example!(0, "");

use cli_testing::{TestContext, cli_test};
use std::{fs, os::unix::fs::symlink};

#[cli_test]
fn writes_and_removes_real_filesystem_values(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let w = cx.workspace()?;
    let p = w.path().join("sample");
    fs::write(&p, b"")?;
    symlink("sample", w.path().join("link"))?;
    for (text, data) in [
        ("0x00FF", b"\0\xff".as_slice()),
        ("0sAP8=", b"\0\xff"),
        ("\"a\\012b\"", b"a\nb"),
        ("plain", b"plain"),
    ] {
        w.cmd()
            .args(["-n", "user.test", "-v", text, "link"])
            .assert()
            .success()
            .stdout("")
            .stderr("");
        if xattr::get(&p, "user.test")?.as_deref() != Some(data) {
            return Err("attribute value differs".into());
        }
    }
    w.cmd()
        .args(["-n", "user.test", "-v", "0xG1", "sample"])
        .assert()
        .failure();
    if xattr::get(&p, "user.test")?.as_deref() != Some(b"plain".as_slice()) {
        return Err("invalid value changed the attribute".into());
    }
    w.cmd()
        .args(["-x", "user.test", "sample"])
        .assert()
        .success();
    if xattr::get(&p, "user.test")?.is_some() {
        return Err("attribute removal failed".into());
    }
    Ok(())
}

#[cli_test]
fn long_help_prints_usage(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let w = cx.workspace()?;
    let output = w.cmd().arg("--help").assert().success().stderr("");
    if !output
        .get_output()
        .stdout
        .windows(6)
        .any(|window| window == b"Usage:")
    {
        return Err("missing usage in help".into());
    }
    Ok(())
}
