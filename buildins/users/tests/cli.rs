use cli_testing::{TestContext, cli_test};

#[cli_test]
fn readme_example(cx: &TestContext) -> cli_testing::Result<()> {
    let work = cx.workspace()?;
    work.copy_input("sessions.utmp", "buildins/users/tests/inputs/sessions.utmp")?;
    work.readme_cmd()?
        .assert()
        .success()
        .stdout("alfa zulu zulu\n")
        .stderr("");
    Ok(())
}
