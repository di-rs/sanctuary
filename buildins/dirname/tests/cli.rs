use cli_testing::{TestContext, cli_test};

cli_testing::readme_example!(0, "src/bin\n.\n");

#[cfg(unix)]
#[cli_test]
fn preserves_non_utf8_parent(cx: &TestContext) {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

    cx.cmd()
        .arg(OsStr::from_bytes(b"dir/\xff/file"))
        .assert()
        .code(0)
        .stdout(b"dir/\xff\n".to_vec())
        .stderr("");
}
