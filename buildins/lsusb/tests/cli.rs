use cli_testing::{TestContext, cli_test};
cli_testing::readme_example!(0, "Bus 001 Device 002: ID 1234:0010 Camera\n");
#[cli_test]
fn rejects_an_invalid_selector(cx: &TestContext) {
    cx.cmd()
        .args(["-d", "broken"])
        .assert()
        .code(1)
        .stdout("")
        .stderr("lsusb: use vendor:product for ID selection\n");
}
