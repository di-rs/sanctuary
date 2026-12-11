use cli_testing::{TestContext, cli_test};
cli_testing::readme_example!(0, ".125\n");

#[cli_test]
fn keeps_operands_between_expressions(cx: &TestContext) {
    cx.cmd()
        .args(["-e", "12sa", "-e", "la 3 * p"])
        .assert()
        .success()
        .stdout("36\n");
    cx.cmd()
        .write_stdin("3 4 + p\n")
        .assert()
        .success()
        .stdout("7\n");
}
#[cli_test]
fn rejects_invalid_arithmetic_and_incomplete_macros(cx: &TestContext) {
    for expr in ["1 0 /", "2 _1 k", "+", "[unfinished", "7 !"] {
        cx.cmd().args(["-e", expr]).assert().failure().stdout("");
    }
}
