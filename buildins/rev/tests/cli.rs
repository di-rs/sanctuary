use cli_testing::{TestContext, cli_test};

cli_testing::readme_example!(0, "tsur\n");

#[cli_test]
fn keeps_unterminated_utf8_records_unterminated(cx: &TestContext) {
    cx.cmd()
        .write_stdin("aé🐈")
        .assert()
        .code(0)
        .stdout("🐈éa")
        .stderr("");
}

#[cli_test]
fn nul_records_leave_embedded_newlines_in_place_as_data(cx: &TestContext) {
    cx.cmd()
        .arg("-0")
        .write_stdin(b"ab\nc\0xy\0".to_vec())
        .assert()
        .code(0)
        .stdout(b"c\nba\0yx\0".to_vec())
        .stderr("");
}
