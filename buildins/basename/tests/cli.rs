use cli_testing::{TestContext, cli_test};

cli_testing::readme_example!(0, "main\n");

#[cfg(unix)]
#[cli_test]
fn preserves_non_utf8_name_and_suffix(cx: &TestContext) {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

    cx.cmd()
        .args([
            OsStr::from_bytes(b"dir/\xff.\xfe"),
            OsStr::from_bytes(b".\xfe"),
        ])
        .assert()
        .code(0)
        .stdout(vec![0xff, b'\n'])
        .stderr("");
}
