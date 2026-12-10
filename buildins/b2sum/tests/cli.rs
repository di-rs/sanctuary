use cli_testing::{TestContext, cli_test};
cli_testing::readme_example!(0, "cf4ab791c62b8d2b2109c90275287816  -\n");
#[cli_test]
fn rejects_non_byte_widths(cx: &TestContext) {
    cx.cmd()
        .args(["-l", "127"])
        .assert()
        .code(1)
        .stdout("")
        .stderr("b2sum: invalid digest length: 127\n");
}
