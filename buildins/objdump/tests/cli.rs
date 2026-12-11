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

#[cli_test]
fn section_filter_can_match_only_one_file(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    let file = dir.copy_input("sample.elf", "a.o")?;
    let mut bytes = std::fs::read(file)?;
    let index = bytes
        .windows(6)
        .position(|w| w == b".data\0")
        .ok_or("missing .data")?;
    *bytes.get_mut(index).ok_or("invalid section offset")? = b'x';
    std::fs::write(dir.path().join("b.o"), bytes)?;
    dir.cmd()
        .args(["-s", "-j", ".data", "b.o", "a.o"])
        .assert()
        .code(0)
        .stderr("");
    Ok(())
}

#[cli_test]
fn section_warnings_follow_the_combined_selection(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    dir.copy_input("sample.elf", "a.o")?;
    dir.cmd()
        .args(["-s", "-j", "missing", "-j", ".data", "a.o"])
        .assert()
        .code(0)
        .stdout(include_str!("expected/data.out").replace("tests/inputs/sample.elf", "a.o"))
        .stderr("");
    let warning = "objdump: warning: section 'missing' mentioned in a -j/--section option, but not found in any input file\n";
    for mode in ["-f", "-s"] {
        dir.cmd()
            .args([mode, "-j", "missing", "-j", "missing", "a.o"])
            .assert()
            .code(0)
            .stderr(warning);
    }
    Ok(())
}
