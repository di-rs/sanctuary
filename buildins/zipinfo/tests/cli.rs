use cli_testing::{TestContext, cli_test};
use std::{fs, process::Command};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[cli_test]
fn readme_example(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    dir.copy_input("archive.zip", "buildins/zipinfo/tests/inputs/archive.zip")?;
    dir.readme_cmd()?
        .assert()
        .success()
        .stdout("dir/record.bin\ndir/\n")
        .stderr("");
    Ok(())
}

#[cli_test]
fn independent_default_listing(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    let path = dir.copy_input("archive.zip", "entries.zip")?;
    let reference = Command::new("/usr/bin/zipinfo").arg(&path).output()?;
    if !reference.status.success() {
        return Err("reference rejected test archive".into());
    }
    cx.cmd()
        .arg(path)
        .assert()
        .success()
        .stdout(reference.stdout)
        .stderr("");
    Ok(())
}

#[cli_test]
fn rejects_truncated_or_spanned_directory(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    let path = dir.copy_input("archive.zip", "entries.zip")?;
    let original = fs::read(&path)?;
    let footer = original
        .windows(4)
        .rposition(|s| s == b"PK\x05\x06")
        .ok_or("missing footer")?;
    for index in [4, 16] {
        let mut data = original.clone();
        *data
            .get_mut(footer.saturating_add(index))
            .ok_or("missing field")? = 1;
        fs::write(&path, data)?;
        cx.cmd().arg(&path).assert().code(1).stdout("");
    }
    fs::write(&path, b"PK\x01")?;
    cx.cmd().arg(&path).assert().code(1).stdout("");
    Ok(())
}
