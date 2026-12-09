use cli_testing::{TestContext, cli_test};

cli_testing::readme_example!(0, " 41 00 5a 0a\n");

#[cli_test]
fn missing_input_still_reads_remaining_files(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    std::fs::write(dir.path().join("valid"), b"hi")?;
    let result = dir
        .cmd()
        .args(["-An", "-tx1", "missing", "valid"])
        .output()?;
    if result.status.code() != Some(1)
        || result.stdout != b" 68 69\n"
        || !String::from_utf8_lossy(&result.stderr).contains("missing")
    {
        return Err(format!("unexpected file processing result: {result:?}").into());
    }
    Ok(())
}

#[cli_test]
fn refuses_skip_beyond_end(cx: &TestContext) {
    cx.cmd()
        .args(["-j", "512"])
        .write_stdin("short")
        .assert()
        .code(1)
        .stdout("")
        .stderr("od: cannot skip past end of combined input\n");
}

#[cli_test]
fn rejects_unsupported_type(cx: &TestContext) -> std::io::Result<()> {
    for kind in ["", "x0", "x3", "x1c", "f8"] {
        let result = cx.cmd().args(["-t", kind]).output()?;
        if result.status.code() != Some(2) || !result.stdout.is_empty() || result.stderr.is_empty()
        {
            return Err(std::io::Error::other(format!(
                "unexpected response for {kind:?}: {result:?}"
            )));
        }
    }
    Ok(())
}

#[cfg(unix)]
#[cli_test]
fn bounded_read_stops_on_an_infinite_input(cx: &TestContext) {
    cx.cmd()
        .args(["-An", "-tx1", "-N1", "/dev/zero"])
        .timeout(std::time::Duration::from_secs(2))
        .assert()
        .code(0)
        .stdout(" 00\n")
        .stderr("");
}
