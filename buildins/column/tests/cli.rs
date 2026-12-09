cli_testing::readme_example!(0, "build  passed\ntest   failed\n");

use cli_testing::{TestContext, cli_test};

#[cli_test]
fn empty_cells_are_kept_and_utf8_display_width_controls_alignment(cx: &TestContext) {
    cx.cmd()
        .args(["-t", "-s", ":", "-o", "|"])
        .write_stdin("表::x\na:b:z\n")
        .assert()
        .success()
        .stdout("表| |x\na |b|z\n");
}
