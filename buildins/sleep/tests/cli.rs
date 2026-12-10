use cli_testing::{TestContext, cli_test};
use std::time::{Duration, Instant};

cli_testing::readme_example!(0, "");

#[cli_test]
fn waits_for_the_sum(cx: &TestContext) {
    let start = Instant::now();
    cx.cmd()
        .args(["0.02", "0.03s"])
        .timeout(Duration::from_secs(5))
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    assert!(start.elapsed() >= Duration::from_millis(50));
}

#[cli_test]
fn validates_all_operands_before_waiting(cx: &TestContext) {
    cx.cmd()
        .args(["infinity", "invalid"])
        .timeout(Duration::from_secs(3))
        .assert()
        .code(1)
        .stdout("")
        .stderr("sleep: invalid duration \"invalid\"\n");
    cx.cmd()
        .arg("nan")
        .assert()
        .code(1)
        .stdout("")
        .stderr("sleep: invalid duration \"nan\"\n");
}
