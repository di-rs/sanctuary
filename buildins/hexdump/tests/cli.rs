use cli_testing::{Command, TestContext, cli_test};
use std::{fs, time::Duration};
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

#[cli_test]
fn byte_limit_skips_unused_fifo_operands(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("one"), b"A")?;
    let status = std::process::Command::new("mkfifo")
        .arg(dir.path().join("unused"))
        .status()?;
    if !status.success() {
        return Err("could not create fixture FIFO".into());
    }
    dir.cmd()
        .timeout(Duration::from_secs(2))
        .args(["-C", "-n", "0", "unused"])
        .assert()
        .success()
        .stdout("")
        .stderr("");
    dir.cmd()
        .timeout(Duration::from_secs(2))
        .args(["-C", "-n", "1", "one", "unused"])
        .assert()
        .success()
        .stdout("00000000  41                                                |A|\n00000001\n")
        .stderr("");
    Ok(())
}
