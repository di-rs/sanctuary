use cli_testing::{TestContext, cli_test};

cli_testing::readme_example!(0, "toolchain\n");

#[cli_test]
fn radix_and_prefix_are_applied_at_the_first_byte(cx: &TestContext) {
    cx.cmd()
        .args(["-f", "-t", "x"])
        .write_stdin(b"ab\0\0test\tpass\xffhi".to_vec())
        .assert()
        .code(0)
        .stderr("")
        .stdout("{standard input}:       4 test\tpass\n");
}

#[cli_test]
fn accepts_runs_across_reader_boundaries(cx: &TestContext) {
    let mut bytes = vec![b'!'; 16_385];
    bytes.extend_from_slice(b"\0ab");
    let mut expected = vec![b'!'; 16_385];
    expected.push(b'\n');
    cx.cmd()
        .args(["-n", "16385"])
        .write_stdin(bytes)
        .assert()
        .code(0)
        .stderr("")
        .stdout(expected);
}

#[cli_test]
fn includes_other_whitespace_only_on_request(cx: &TestContext) {
    cx.cmd()
        .args(["-w", "-n", "3"])
        .write_stdin(b"a\x0bb\r\nc\0".to_vec())
        .assert()
        .code(0)
        .stderr("")
        .stdout("a\x0bb\r\nc\n");
}
