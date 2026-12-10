use cli_testing::{TestContext, cli_test};
cli_testing::readme_example!(0, "tcp                   6 TCP\n");
#[cli_test]
fn verifies_an_account_by_both_name_and_numeric_id(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let name = cx
        .cmd()
        .args(["passwd", "root"])
        .assert()
        .code(0)
        .stderr("");
    let id = cx.cmd().args(["passwd", "0"]).assert().code(0).stderr("");
    if name.get_output().stdout != id.get_output().stdout
        || !name.get_output().stdout.starts_with(b"root:")
    {
        return Err("inconsistent root account lookup".into());
    }
    Ok(())
}
