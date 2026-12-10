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

#[cli_test]
fn invalid_filter_is_independent_of_inventory(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    std::fs::write(dir.path().join("empty"), "")?;
    dir.copy_input("dump", "devices")?;
    for dump in ["empty", "devices"] {
        dir.cmd()
            .args(["-n", "-F", dump, "-d", "ffff:nothex"])
            .assert()
            .code(1)
            .stdout("")
            .stderr("lspci: invalid digit found in string\n");
    }
    Ok(())
}
