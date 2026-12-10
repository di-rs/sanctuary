cli_testing::readme_example!(0, "1.0Ki\n1.5Ki\n");

#[cfg(unix)]
#[cli_testing::cli_test]
fn preserves_binary_fields_in_operands(cx: &cli_testing::TestContext) {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

    cx.cmd()
        .args(["--to=iec-i", "--"])
        .arg(OsStr::from_bytes(b"1024 \xff\x80"))
        .arg(OsStr::from_bytes(b"   2048\t\xfe"))
        .assert()
        .code(0)
        .stdout(include_bytes!("expected/binary-records.out").to_vec())
        .stderr("");
}
