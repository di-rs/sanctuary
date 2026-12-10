use cli_testing::{TestContext, cli_test};
use std::fs;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[cli_test]
fn readme_example(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    dir.copy_input("sample.elf", "buildins/addr2line/tests/inputs/sample.elf")?;
    dir.readme_cmd()?
        .assert()
        .success()
        .stdout("increment\nsample.c:2\n")
        .stderr("");
    Ok(())
}

#[cli_test]
fn stdin_keeps_input_order_and_handles_unknowns(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    let file = dir.copy_input("sample.elf", "sample")?;
    cx.cmd()
        .args(["-fs", "-e"])
        .arg(file)
        .write_stdin("1020\ninvalid\n0x1008\n")
        .assert()
        .success()
        .stdout("main\nsample.c:5\n??\n??:0\nincrement\nsample.c:2\n")
        .stderr("");
    Ok(())
}

#[cli_test]
fn invalid_file_or_absent_section_is_failure(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    let file = dir.copy_input("sample.elf", "sample")?;
    cx.cmd()
        .args(["-j", "missing", "-e"])
        .arg(file)
        .arg("0")
        .assert()
        .code(1)
        .stdout("");
    fs::write(dir.path().join("bad"), b"not an executable")?;
    cx.cmd()
        .current_dir(dir.path())
        .args(["-e", "bad", "0"])
        .assert()
        .code(1)
        .stdout("");
    Ok(())
}
