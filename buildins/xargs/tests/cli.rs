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

#[cfg(target_os = "linux")]
#[cli_test]
fn retries_oversized_batches_in_order_with_their_fixed_arguments(cx: &TestContext) {
    let empty_env_command = cx.std_command();
    let mut command = cli_testing::Command::new("/bin/sh");
    let input = "a b c d ".repeat(7_500);
    command
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .args(["-c", r#"ulimit -s 256 && exec "$@" "#, "sh"])
        .arg(empty_env_command.get_program())
        .args(["/usr/bin/printf", "<%s>\\n"])
        .write_stdin(input)
        .assert()
        .success()
        .stdout("<a>\n<b>\n<c>\n<d>\n".repeat(7_500))
        .stderr("");
}
