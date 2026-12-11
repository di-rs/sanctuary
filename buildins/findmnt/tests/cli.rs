use cli_testing::{TestContext, cli_test};
cli_testing::readme_example!(0, "/\n");

#[cli_test]
fn selects_the_longest_enclosing_record_and_decodes_paths(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let output = cx
        .cmd()
        .args([
            "-J",
            "-F",
            "tests/inputs/table",
            "-T",
            "/mnt/data/other mount/file",
            "-o",
            "TARGET,SOURCE,OPTIONS",
        ])
        .assert()
        .code(0)
        .stderr("");
    let value: serde_json::Value = serde_json::from_slice(&output.get_output().stdout)?;
    if value
        != serde_json::json!({"filesystems":[{"target":"/mnt/data/other mount","source":"/dev/data[/sub]","options":"ro"}]})
    {
        return Err("incorrect mount selection or mountinfo decoding".into());
    }
    Ok(())
}
