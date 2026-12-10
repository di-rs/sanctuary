use cli_testing::{TestContext, cli_test};
use std::{
    ffi::OsStr,
    os::unix::{ffi::OsStrExt, fs::symlink},
};

type Result = std::result::Result<(), Box<dyn std::error::Error>>;

cli_testing::readme_example!(0, "payload\n");

#[cli_test]
fn targets_preserve_opaque_bytes_and_multiple_operand_status(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    symlink(OsStr::from_bytes(b"../bad\xff"), dir.path().join("link"))?;
    dir.cmd()
        .args(["-n", "link"])
        .assert()
        .code(0)
        .stdout(b"../bad\xff".as_slice())
        .stderr("");
    dir.cmd()
        .args(["-z", "missing", "link"])
        .assert()
        .code(1)
        .stdout(b"../bad\xff\0".as_slice())
        .stderr("");
    dir.cmd()
        .args(["-ve", "link"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains("link"));
    Ok(())
}
