use cli_testing::{TestContext, cli_test};
cli_testing::readme_example!(0, "build\n");

#[cli_test]
fn rejects_invalid_yaml_and_filter(cx: &TestContext) {
    cx.cmd()
        .arg(".")
        .write_stdin("map: [unclosed\n")
        .assert()
        .code(1);
    cx.cmd()
        .arg("unsupported()")
        .write_stdin("ok: true")
        .assert()
        .code(3);
    cx.cmd().arg(".").write_stdin("a: {<<: 1}").assert().code(1);
}

#[cli_test]
fn keeps_missing_inputs_distinct_from_null(cx: &TestContext) {
    cx.cmd()
        .args(["-ec", "."])
        .write_stdin("# comments only\n")
        .assert()
        .code(4)
        .stdout("");
    cx.cmd()
        .args(["-ec", "."])
        .write_stdin("---\n")
        .assert()
        .code(1)
        .stdout("null\n");
}

#[cli_test]
fn rejects_binary_and_sexagesimal_explicit_integers(cx: &TestContext) {
    for input in [
        "value: !!int 0b11",
        "value: !!int \"0b11\"",
        "value: !!int 1:20",
    ] {
        cx.cmd()
            .arg(".")
            .write_stdin(input)
            .assert()
            .code(1)
            .stdout("");
    }
}
