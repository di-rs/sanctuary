use cli_testing::{Command, TestContext, cli_test};

cli_testing::readme_example!(0, "8\n");

#[cli_test]
fn matches_system_limits(cx: &TestContext) {
    for args in [
        &["PAGESIZE"][..],
        &["LONG_BIT"],
        &["CLK_TCK"],
        &["ARG_MAX"],
        &["NAME_MAX", "."],
        &["PIPE_BUF", "."],
    ] {
        let reference = Command::new("/usr/bin/getconf").args(args).assert().code(0);
        cx.cmd()
            .args(args)
            .assert()
            .code(0)
            .stdout(reference.get_output().stdout.clone())
            .stderr("");
    }
}

#[cli_test]
fn rejects_invalid_queries(cx: &TestContext) {
    for (args, message) in [
        (&["NAME_MAX"][..], "NAME_MAX requires a path"),
        (&["LONG_BIT", "."], "LONG_BIT does not accept a path"),
        (&["IMAGINARY"], "unknown variable: IMAGINARY"),
    ] {
        cx.cmd()
            .args(args)
            .assert()
            .code(1)
            .stdout("")
            .stderr(format!("getconf: {message}\n"));
    }
}
