use cli_testing::{TestContext, cli_test};
use std::{
    ffi::OsStr,
    fs,
    os::unix::{ffi::OsStrExt, fs::symlink},
};

cli_testing::readme_example!(0, "");

#[cli_test]
fn follows_links_for_existence(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let name = OsStr::new("record");
    fs::write(dir.path().join(name), b"test")?;
    symlink(name, dir.path().join("alias"))?;
    dir.cmd()
        .args([name, OsStr::new("-ef"), OsStr::new("alias")])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    fs::remove_file(dir.path().join(name))?;
    dir.cmd()
        .args(["-e", "alias"])
        .assert()
        .code(1)
        .stdout("")
        .stderr("");
    dir.cmd()
        .args(["-L", "alias"])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    Ok(())
}

#[cli_test]
fn invalid_integer_reports_a_syntax_error(cx: &TestContext) {
    cx.cmd()
        .args(["3.5", "-gt", "1"])
        .assert()
        .code(2)
        .stdout("")
        .stderr("test: integer expression expected\n");
}

#[cli_test]
fn compares_non_utf8_operands(cx: &TestContext) {
    let value = OsStr::from_bytes(b"non-utf8-\xff");
    cx.cmd()
        .args([value, OsStr::new("="), value])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
}

#[cli_test]
fn empty_parentheses_are_a_syntax_error(cx: &TestContext) {
    cx.cmd()
        .args(["(", ")"])
        .assert()
        .code(2)
        .stdout("")
        .stderr("test: invalid expression\n");
}
