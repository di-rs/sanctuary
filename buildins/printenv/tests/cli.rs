use cli_testing::{TestContext, cli_test};

cli_testing::readme_example!(0, "amber\n");

#[cfg(unix)]
#[cli_test]
fn lists_the_complete_synthetic_environment(cx: &TestContext) {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

    let key = OsStr::from_bytes(b"KEY\xff");
    let value = OsStr::from_bytes(b"data\xfe\nline");
    let listing = cx
        .cmd()
        .env_clear()
        .env(key, value)
        .arg("-0")
        .assert()
        .code(0)
        .stderr("");
    let entries: Vec<_> = listing
        .get_output()
        .stdout
        .split_inclusive(|&byte| byte == 0)
        .filter(|&entry| entry != b"__LLVM_PROFILE_RT_INIT_ONCE=__LLVM_PROFILE_RT_INIT_ONCE\0")
        .collect();
    assert_eq!(entries, [b"KEY\xff=data\xfe\nline\0".as_slice()]);
    cx.cmd()
        .env_clear()
        .env(key, value)
        .arg(key)
        .assert()
        .code(0)
        .stdout(b"data\xfe\nline\n".to_vec())
        .stderr("");
}

#[cli_test]
fn quotes_complete_records(cx: &TestContext) {
    let output = cx
        .cmd()
        .env_clear()
        .env("MODE", "a=b")
        .assert()
        .success()
        .stderr("");
    let rows: Vec<_> = output
        .get_output()
        .stdout
        .split_inclusive(|&byte| byte == b'\n')
        .filter(|&row| row != b"__LLVM_PROFILE_RT_INIT_ONCE=__LLVM_PROFILE_RT_INIT_ONCE\n")
        .collect();
    assert_eq!(rows, [b"MODE='a=b'\n".as_slice()]);
}
