use cli_testing::{TestContext, cli_test};
use std::{fs, process::Command};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[cli_test]
fn readme_example(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    dir.copy_input("library.a", "buildins/ranlib/tests/inputs/library.a")?;
    dir.readme_cmd()?.assert().success().stdout("").stderr("");
    if fs::read(dir.path().join("library.a"))? != include_bytes!("inputs/native-index.a").as_slice()
    {
        return Err("index bytes differ from LLVM".into());
    }
    Ok(())
}
#[cli_test]
fn native_nm_reads_member_offsets_and_indexing_is_repeatable(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    let archive = dir.copy_input("library.a", "lib.a")?;
    let oracle = dir.copy_input("native-index.a", "oracle.a")?;
    let expected = Command::new("/usr/bin/nm")
        .arg("--print-armap")
        .arg(&oracle)
        .output()?;
    if !expected.status.success() {
        return Err("native nm rejected the reference archive".into());
    }
    for _ in 0..2 {
        cx.cmd()
            .arg("-D")
            .arg(&archive)
            .assert()
            .success()
            .stdout("")
            .stderr("");
        let out = Command::new("/usr/bin/nm")
            .arg("--print-armap")
            .arg(&archive)
            .output()?;
        if !out.status.success()
            || out.stdout != expected.stdout
            || fs::read(&archive)? != fs::read(&oracle)?
        {
            return Err("archive index changed or differs from independent tool".into());
        }
    }
    Ok(())
}
#[cli_test]
fn malformed_archive_is_preserved(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    let file = dir.path().join("bad.a");
    fs::write(&file, b"!<arch>\nshort")?;
    cx.cmd().arg(&file).assert().code(1).stdout("");
    if fs::read(file)? != b"!<arch>\nshort" {
        return Err("input changed on error".into());
    }
    Ok(())
}

#[cli_test]
fn empty_archive_stays_empty(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    let file = dir.path().join("empty.a");
    fs::write(&file, b"!<arch>\n")?;
    cx.cmd().arg(&file).assert().success().stdout("").stderr("");
    if fs::read(file)? != b"!<arch>\n" {
        return Err("empty archive gained an index".into());
    }
    Ok(())
}
