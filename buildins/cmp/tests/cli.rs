use cli_testing::{TestContext, cli_test};

cli_testing::readme_example!(0, "");

#[cli_test]
fn limits_and_skips_are_measured_before_comparison(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    std::fs::write(dir.path().join("left"), b"xxmatch1")?;
    std::fs::write(dir.path().join("right"), b"zmatch2")?;
    dir.cmd()
        .args(["-i", "2:1", "-n", "5", "left", "right"])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    dir.cmd()
        .args(["-i", "2:1", "left", "right"])
        .assert()
        .code(1)
        .stdout("left right differ: char 6, line 1\n")
        .stderr("");
    Ok(())
}
