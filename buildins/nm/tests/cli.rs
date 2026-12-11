use cli_testing::{TestContext, cli_test};
use std::{fs, process::Command};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[cli_test]
fn readme_example(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    dir.copy_input("sample.elf", "buildins/nm/tests/inputs/sample.elf")?;
    dir.readme_cmd()?
        .assert()
        .success()
        .stdout("compute\nexternal\npublished\n")
        .stderr("");
    Ok(())
}

#[cli_test]
fn types_addresses_and_sort_match_native_nm(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    let input = dir.copy_input("sample.elf", "sample.o")?;
    for flags in [vec![], vec!["-n"], vec!["-jr"], vec!["-g"], vec!["-u"]] {
        let reference = Command::new("/usr/bin/nm")
            .args(&flags)
            .arg(&input)
            .output()?;
        if !reference.status.success() {
            return Err("native nm failed".into());
        }
        cx.cmd()
            .args(&flags)
            .arg(&input)
            .assert()
            .success()
            .stdout(reference.stdout)
            .stderr("");
    }
    Ok(())
}

#[cli_test]
fn handles_an_unreadable_object_and_continues(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    dir.copy_input("sample.elf", "sample.o")?;
    fs::write(dir.path().join("bad.o"), b"not an object")?;
    cx.cmd()
        .current_dir(dir.path())
        .args(["-uj", "bad.o", "sample.o"])
        .assert()
        .code(1)
        .stdout("\nsample.o:\nexternal\n");
    Ok(())
}
