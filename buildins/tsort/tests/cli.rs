cli_testing::readme_example!(0, "build\ntest\npublish\n");

use cli_testing::{TestContext, cli_test};

#[cli_test]
fn cycles_set_an_unsuccessful_exit_status(cx: &TestContext) {
    cx.cmd()
        .write_stdin("a b b a")
        .assert()
        .failure()
        .stderr("tsort: input contains a loop\n");
}

#[cli_test]
fn unpaired_tokens_are_rejected(cx: &TestContext) {
    cx.cmd().write_stdin("a b c").assert().failure().stdout("");
}
