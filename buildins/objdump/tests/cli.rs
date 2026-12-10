use cli_testing::{TestContext, cli_test};
use std::fs;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[cli_test]
fn readme_example(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    let path = "buildins/objdump/tests/inputs/sample.elf";
    dir.copy_input("sample.elf", path)?;
    let expected = include_str!("expected/data.out").replace("tests/inputs/sample.elf", path);
    dir.readme_cmd()?
        .assert()
        .success()
        .stdout(expected)
        .stderr("");
    Ok(())
}

#[cli_test]
fn failed_object_does_not_hide_other_results(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("bad"), b"not an object")?;
    dir.copy_input("sample.elf", "sample.o")?;
    let expected = include_str!("expected/file.out").replace("tests/inputs/sample.elf", "sample.o");
    cx.cmd()
        .current_dir(dir.path())
        .args(["-f", "bad", "sample.o"])
        .assert()
        .code(1)
        .stdout(expected);
    Ok(())
}
