use cli_testing::{TestContext, cli_test};

#[cli_test]
fn skips_a_missing_operand_and_processes_the_next(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    std::fs::write(dir.path().join("valid"), b"plain\n")?;
    let result = dir.cmd().args(["missing", "valid"]).output()?;
    if result.status.code() != Some(1)
        || result.stdout != b"plain\n"
        || !String::from_utf8_lossy(&result.stderr).contains("missing")
    {
        return Err(format!("unexpected file processing result: {result:?}").into());
    }
    Ok(())
}

#[cli_test]
fn rejects_invalid_tab_stops(cx: &TestContext) -> std::io::Result<()> {
    for stops in ["0", "2,2", "4,2", "3,+2,8", "++4", "x"] {
        let result = cx.cmd().args(["-t", stops]).output()?;
        if result.status.code() != Some(2) || !result.stdout.is_empty() || result.stderr.is_empty()
        {
            return Err(std::io::Error::other(format!(
                "unexpected response for {stops:?}: {result:?}"
            )));
        }
    }
    Ok(())
}

cli_testing::readme_example!(0, "ID  NAME\n1   Ada\n");
