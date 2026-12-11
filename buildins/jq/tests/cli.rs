use cli_testing::{TestContext, cli_test};
cli_testing::readme_example!(0, "alpha\n");

#[cli_test]
fn supports_optional_iteration_and_reports_input_errors(cx: &TestContext) {
    cx.cmd()
        .args(["-ce", ".[]?"])
        .write_stdin("false")
        .assert()
        .code(4)
        .stdout("")
        .stderr("");
    cx.cmd()
        .args(["-c", "."])
        .write_stdin("{")
        .assert()
        .code(4)
        .stdout("");
    cx.cmd()
        .args(["-c", ".[]"])
        .write_stdin("true")
        .assert()
        .code(5)
        .stdout("");
    cx.cmd()
        .args(["-n", "unknown_function"])
        .assert()
        .code(3)
        .stdout("");
}

#[cli_test]
fn rejects_partial_or_padded_numeric_strings(cx: &TestContext) {
    for text in ["1e", "-.", "1e+", "1.2.3", " 1", "1 "] {
        cx.cmd()
            .args(["-n", "--arg", "value", text, "$value | tonumber"])
            .assert()
            .code(5)
            .stdout("");
    }
}
