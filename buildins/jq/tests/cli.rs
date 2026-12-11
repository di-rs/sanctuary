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

#[cli_test]
fn preserves_results_before_a_filter_error(cx: &TestContext) {
    for (filter, expected) in [
        (".[] | .name", "a\n"),
        (".[].name", "a\n"),
        ("(.[] | .name) // 8", "a\n"),
        ("select(.[] | .name) | length", "3\n"),
        ("(0, 1) == (.[] | .name)", "false\nfalse\n"),
        ("8, [.[] | .name]", "8\n"),
        ("map(.name)", ""),
    ] {
        cx.cmd()
            .args(["-cr", filter])
            .write_stdin(r#"[{"name":"a"},1,{"name":"b"}]"#)
            .assert()
            .code(5)
            .stdout(expected)
            .stderr("jq: cannot index number\n");
    }
}

#[cli_test]
fn continues_with_later_inputs_after_a_filter_error(cx: &TestContext) {
    for (next, status, expected) in [
        (r#"[{"name":"after"}]"#, 0, "a\nafter\n"),
        ("[]", 4, "a\n"),
        (r#"[{"name":false}]"#, 1, "a\nfalse\n"),
    ] {
        cx.cmd()
            .args(["-er", ".[] | .name"])
            .write_stdin(format!("{}\n{next}\n", r#"[{"name":"a"},1]"#))
            .assert()
            .code(status)
            .stdout(expected)
            .stderr("jq: cannot index number\n");
    }
}
