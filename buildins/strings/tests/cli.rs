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

#[cfg(unix)]
#[cli_test]
fn reports_a_read_error_and_scans_later_operands(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    std::fs::create_dir(dir.path().join("unreadable-directory"))?;
    std::fs::write(dir.path().join("next-file"), b"valid")?;
    let result = dir
        .cmd()
        .args(["unreadable-directory", "next-file"])
        .assert()
        .code(1)
        .stdout("valid\n");
    if !String::from_utf8_lossy(&result.get_output().stderr).contains("unreadable-directory") {
        return Err("read diagnostic omitted the operand".into());
    }
    Ok(())
}
