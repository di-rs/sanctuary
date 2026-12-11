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

#[cli_test]
fn retains_completed_results_and_continues_with_later_yaml_documents(cx: &TestContext) {
    let bad = "- name: a\n- 1\n- name: never\n";
    for (filter, expected) in [(".[] | .name", "a\n"), ("[.[] | .name]", "")] {
        cx.cmd()
            .args(["-r", filter])
            .write_stdin(bad)
            .assert()
            .code(5)
            .stdout(expected)
            .stderr("yq: cannot index number\n");
    }
    cx.cmd()
        .args(["-er", ".[] | .name"])
        .write_stdin(format!("{bad}---\n- name: after\n"))
        .assert()
        .code(0)
        .stdout("a\nafter\n")
        .stderr("yq: cannot index number\n");
}
