cli_testing::readme_example!(0, "3\n");

use cli_testing::{TestContext, cli_test};

#[cli_test]
fn division_by_zero_is_a_runtime_error_unless_the_branch_is_skipped(cx: &TestContext) {
    cx.cmd().args(["9", "/", "0"]).assert().code(2).stdout("");
    cx.cmd()
        .args(["0", "&", "9", "/", "0"])
        .assert()
        .code(1)
        .stdout("0\n");
}
