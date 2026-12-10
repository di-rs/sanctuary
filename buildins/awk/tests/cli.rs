use cli_testing::{TestContext, cli_test};

type Result = std::result::Result<(), Box<dyn std::error::Error>>;

cli_testing::readme_example!(0, "api\n");

#[cli_test]
fn file_boundaries_and_dynamic_fields(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    std::fs::write(dir.path().join("a"), "first\nsecond\n")?;
    std::fs::write(dir.path().join("b"), "third")?;
    dir.cmd()
        .args(["{print NR,FNR,$NF}", "a", "b"])
        .assert()
        .code(0)
        .stdout("1 1 first\n2 2 second\n3 1 third\n")
        .stderr("");
    Ok(())
}

#[cli_test]
fn invalid_program_fails_before_reading_input(cx: &TestContext) {
    cx.cmd()
        .args(["{print", "missing"])
        .assert()
        .code(2)
        .stdout("");
}

#[cli_test]
fn begin_only_finishes_without_opening_input(cx: &TestContext) {
    cx.cmd()
        .args([r#"BEGIN {print "ready"}"#, "absent"])
        .assert()
        .code(0)
        .stdout("ready\n")
        .stderr("");
}
