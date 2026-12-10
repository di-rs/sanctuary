use cli_testing::{TestContext, cli_test};

cli_testing::readme_example!(0, "360: 2^3 3^2 5\n");

#[cli_test]
fn rejects_invalid_numbers_and_continues(cx: &TestContext) {
    let result = cx
        .cmd()
        .args(["-h", "25", "18446744073709551616", "invalid", "9"])
        .assert()
        .code(1)
        .stdout("25: 5^2\n9: 3^2\n");
    let errors = String::from_utf8_lossy(&result.get_output().stderr);
    assert!(errors.contains("18446744073709551616") && errors.contains("invalid"));
}

#[cli_test]
fn help_uses_long_option(cx: &TestContext) {
    let result = cx.cmd().arg("--help").assert().success().stderr("");
    assert!(String::from_utf8_lossy(&result.get_output().stdout).contains("--exponents"));
}
