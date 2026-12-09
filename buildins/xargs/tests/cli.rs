cli_testing::readme_example!(0, "[first file]\n[second]\n");

use cli_testing::{TestContext, cli_test};

#[cli_test]
fn a_child_exit_255_stops_subsequent_work(cx: &TestContext) {
    cx.cmd()
        .args([
            "-n1",
            "/bin/sh",
            "-c",
            "printf '%s\\n' \"$1\"; exit 255",
            "sh",
        ])
        .write_stdin("first second third")
        .assert()
        .code(124)
        .stdout("first\n");
}

#[cli_test]
fn argument_bytes_are_literal_without_utf8_or_shell_interpolation(cx: &TestContext) {
    cx.cmd()
        .args(["-0", "/usr/bin/printf", "<%s>"])
        .write_stdin(b"\xff\0$(echo danger)\0".to_vec())
        .assert()
        .success()
        .stdout(b"<\xff><$(echo danger)>".to_vec());
}
