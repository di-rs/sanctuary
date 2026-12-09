use cli_testing::{TestContext, cli_test};

cli_testing::readme_example!(0, "amber\n");

#[cfg(unix)]
#[cli_test]
fn lists_the_complete_synthetic_environment(cx: &TestContext) {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

    let key = OsStr::from_bytes(b"KEY\xff");
    let value = OsStr::from_bytes(b"data\xfe\nline");
    cx.cmd()
        .env_clear()
        .env(key, value)
        .arg("-0")
        .assert()
        .code(0)
        .stdout(b"KEY\xff=data\xfe\nline\0".to_vec())
        .stderr("");
    cx.cmd()
        .env_clear()
        .env(key, value)
        .arg(key)
        .assert()
        .code(0)
        .stdout(b"data\xfe\nline\n".to_vec())
        .stderr("");
}
