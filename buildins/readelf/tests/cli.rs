use cli_testing::{TestContext, cli_test};
use std::fs;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[cli_test]
fn readme_example(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    dir.copy_input("sample.elf", "buildins/readelf/tests/inputs/sample.elf")?;
    dir.readme_cmd()?
        .assert()
        .success()
        .stdout(include_bytes!("expected/demo.out").as_slice())
        .stderr("");
    Ok(())
}

#[cli_test]
fn numeric_section_and_missing_section_have_independent_outcomes(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    dir.copy_input("sample.elf", "sample.o")?;
    cx.cmd()
        .current_dir(dir.path())
        .args(["-p", "1", "sample.o"])
        .assert()
        .success()
        .stdout(include_bytes!("expected/strings.out").as_slice())
        .stderr("");
    cx.cmd()
        .current_dir(dir.path())
        .args(["-x", "absent", "sample.o"])
        .assert()
        .success()
        .stdout("")
        .stderr("readelf: warning: 'sample.o': could not find section 'absent'\n");
    Ok(())
}

#[cli_test]
fn malformed_file_returns_failure(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("short"), b"\x7fELF")?;
    cx.cmd()
        .current_dir(dir.path())
        .args(["-h", "short"])
        .assert()
        .code(1)
        .stdout("");
    Ok(())
}
