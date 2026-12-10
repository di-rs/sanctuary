use cli_testing::{TestContext, cli_test};

cli_testing::readme_example!(0, "1:main\n2:cli\n");

#[cli_test]
fn delayed_first_job_keeps_groups_together(cx: &TestContext) {
    cx.cmd()
        .args([
            "-kj2",
            "if test {} = slow; then sleep .1; fi; printf '%s\\n' {} {}",
            ":::",
            "slow",
            "fast",
            "last",
        ])
        .assert()
        .success()
        .stdout("slow\nslow\nfast\nfast\nlast\nlast\n");
}

#[cli_test]
fn replacement_preserves_non_utf8_and_shell_bytes(cx: &TestContext) {
    cx.cmd()
        .args(["-0k", "printf '%s' {}"])
        .write_stdin(b"\xff\x00$(echo surprise)\x00".to_vec())
        .assert()
        .success()
        .stdout(b"\xff$(echo surprise)".to_vec());
}
