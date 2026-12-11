use cli_testing::{TestContext, cli_test};
cli_testing::readme_example!(0, "fast\n");

#[cli_test]
fn converts_surrogate_pairs_and_latin1(cx: &TestContext) {
    cx.cmd()
        .args(["-f", "UTF-8", "-t", "UTF-16BE"])
        .write_stdin("é🦊")
        .assert()
        .success()
        .stdout(vec![0, 0xe9, 0xd8, 0x3e, 0xdd, 0x8a])
        .stderr("");
    cx.cmd()
        .args(["-f", "UTF-32LE", "-t", "ISO-8859-1"])
        .write_stdin(vec![0xe9, 0, 0, 0])
        .assert()
        .success()
        .stdout(vec![0xe9])
        .stderr("");
}

#[cli_test]
fn malformed_input_preserves_the_converted_prefix(cx: &TestContext) {
    cx.cmd()
        .args(["-f", "UTF-16LE", "-t", "UTF-8"])
        .write_stdin(vec![65, 0, 0xff])
        .assert()
        .code(1)
        .stdout("A")
        .stderr("iconv: incomplete character or shift sequence at end of buffer\n");
    cx.cmd()
        .args(["-f", "UTF-8", "-t", "ASCII"])
        .write_stdin("aéb")
        .assert()
        .code(1)
        .stdout("a")
        .stderr("iconv: illegal input sequence at position 1\n");
}
