use cli_testing::{TestContext, cli_test};
use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

cli_testing::readme_example!(0, "Hello, Sanctuary\n");

#[cli_test]
fn preserves_raw_bytes_and_does_not_rescan_values(cx: &TestContext) {
    cx.cmd()
        .env("A", OsStr::from_bytes(b"\xff$B"))
        .env("B", "wrong")
        .write_stdin(b"\x80${A}\0".as_slice())
        .assert()
        .success()
        .stdout(b"\x80\xff$B\0".as_slice())
        .stderr("");
}

#[cli_test]
fn missing_format_and_extra_operands_are_errors(cx: &TestContext) {
    cx.cmd().arg("-v").assert().code(2).stdout("");
    cx.cmd().args(["a", "b"]).assert().code(2).stdout("");
}
