use cli_testing::{TestContext, cli_test};
use std::os::unix::ffi::OsStringExt;

cli_testing::readme_example!(0, " -a -v --output 'result file' -- 'input'\n");

#[cli_test]
fn quoted_non_utf8_argument_is_preserved_byte_for_byte(cx: &TestContext) {
    let raw = std::ffi::OsString::from_vec(vec![255, b' ', b'\'', b'x']);
    cx.cmd()
        .args(["-o", "", "--"])
        .arg(raw)
        .assert()
        .success()
        .stdout(b" -- '\xff '\\''x'\n".to_vec());
}

#[cli_test]
fn suppress_output_preserves_failure_status(cx: &TestContext) {
    cx.cmd()
        .args(["-Q", "-q", "-o", "a", "--", "-x"])
        .assert()
        .code(1)
        .stdout("")
        .stderr("");
}
