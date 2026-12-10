use cli_testing::{TestContext, cli_test};
use std::time::{Duration, Instant};

cli_testing::readme_example!(0, "first\nsecond\n");

#[cli_test]
fn rate_limited_copy_takes_time(cx: &TestContext) {
    let started = Instant::now();
    cx.cmd()
        .args(["-qL", "20"])
        .write_stdin("1234")
        .assert()
        .success()
        .stdout("1234");
    assert!(started.elapsed() >= Duration::from_millis(180));
}

#[cli_test]
fn ticks_during_a_rate_limited_copy(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let output = cx
        .cmd()
        .args(["-nbi", ".1", "-L", "10"])
        .write_stdin("1234")
        .output()?;
    if !output.status.success() {
        return Err("transfer failed".into());
    }
    let counts: Vec<_> = output
        .stderr
        .split(|&byte| byte == b'\n')
        .filter(|line| !line.is_empty())
        .collect();
    if counts.len() < 2 || counts.last().copied() != Some(b"4".as_slice()) {
        return Err("expected intermediate counts and final count four".into());
    }
    Ok(())
}
