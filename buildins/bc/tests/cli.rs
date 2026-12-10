use cli_testing::{TestContext, cli_test};
cli_testing::readme_example!(0, "2.125\n");

#[cli_test]
fn rejects_invalid_programs(cx: &TestContext) {
    for expr in [
        "1/0",
        "((1+2)",
        "x=",
        "1 2",
        "1; /* unclosed",
        "scale=-1",
        "define f(x)",
    ] {
        cx.cmd().write_stdin(expr).assert().failure();
    }
}

#[cli_test]
fn evaluates_multiple_files_and_stdin_in_order(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let d = cx.workspace()?;
    std::fs::write(d.path().join("one.bc"), "x=2\n")?;
    std::fs::write(d.path().join("two.bc"), "x=x^6\n")?;
    d.cmd()
        .args(["one.bc", "two.bc"])
        .write_stdin("x+1\n")
        .assert()
        .success()
        .stdout("65\n");
    Ok(())
}

#[cli_test]
fn rejects_alternate_radices(cx: &TestContext) {
    for assignment in ["ibase=2", "obase=16"] {
        cx.cmd()
            .write_stdin(assignment)
            .assert()
            .code(1)
            .stdout("")
            .stderr("bc: only decimal radix is supported\n");
    }
}
