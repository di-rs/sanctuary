use cli_testing::{Command, TestContext, cli_test};
use std::fs;
cli_testing::readme_example!(
    0,
    "00000000  41 42                                             |AB|\n00000002\n"
);

#[cli_test]
fn default_words_cross_file_boundaries(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = cx.workspace()?;
    fs::write(workspace.path().join("first"), b"a")?;
    fs::write(workspace.path().join("second"), b"bcd")?;
    let expected = Command::new("/usr/bin/hexdump")
        .current_dir(workspace.path())
        .args(["first", "second"])
        .assert()
        .code(0);
    workspace
        .cmd()
        .args(["first", "second"])
        .assert()
        .code(0)
        .stderr("")
        .stdout(expected.get_output().stdout.clone());
    Ok(())
}
