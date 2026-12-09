use cli_testing::{TestContext, cli_test};

cli_testing::readme_example!(0, "5, 3, 1, -1\n");

#[cli_test]
fn rejects_zero_increment_and_malformed_numbers(cx: &TestContext) -> std::io::Result<()> {
    for args in [["1", "0", "3"], ["1", "2..0", "3"], ["1", "1", "nan"]] {
        let output = cx.cmd().args(args).output()?;
        if output.status.code() != Some(1)
            || !output.stdout.is_empty()
            || !output.stderr.starts_with(b"seq:")
        {
            return Err(std::io::Error::other(format!(
                "unexpected response for {args:?}: {output:?}"
            )));
        }
    }
    Ok(())
}

#[cfg(unix)]
#[cli_test]
fn arbitrary_separator_bytes(cx: &TestContext) {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
    cx.cmd()
        .arg("-s")
        .arg(OsStr::from_bytes(b"\xff"))
        .args(["2", "3"])
        .assert()
        .code(0)
        .stdout(b"2\xff3\n".to_vec())
        .stderr("");
}
