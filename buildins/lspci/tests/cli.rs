use cli_testing::{TestContext, cli_test};
cli_testing::readme_example!(0, "00:01.0 0200: 1234:5678 (rev 01)\n");
#[cli_test]
fn fails_on_a_truncated_header(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let ws = cx.workspace()?;
    std::fs::write(ws.path().join("bad"), "00:01.0 Device\n00: 34 12\n")?;
    ws.cmd()
        .args(["-F", "bad"])
        .assert()
        .code(1)
        .stderr("lspci: incomplete PCI configuration header\n")
        .stdout("");
    Ok(())
}
