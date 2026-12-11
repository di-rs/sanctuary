cli_testing::readme_example!(0, "job=ready\r\n");

use cli_testing::{TestContext, cli_test};
use std::{fs, io, os::unix::fs::symlink};

#[cli_test]
fn binary_and_symlink_operands_are_skipped(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let root = dir.path();
    fs::write(root.join("target"), b"original\n")?;
    fs::write(root.join("binary"), b"prefix\r\n\0tail")?;
    symlink("target", root.join("link"))?;
    dir.cmd()
        .args(["-q", "link", "binary"])
        .assert()
        .success()
        .stdout("")
        .stderr("");
    dir.cmd().args(["-qn", "binary", "new"]).assert().success();
    dir.cmd().args(["-qn", "target", "link"]).assert().success();
    if !fs::symlink_metadata(root.join("link"))?.is_symlink()
        || fs::read(root.join("target"))? != b"original\n"
        || fs::read(root.join("binary"))? != b"prefix\r\n\0tail"
        || fs::symlink_metadata(root.join("new"))
            .err()
            .map(|e| e.kind())
            != Some(io::ErrorKind::NotFound)
    {
        return Err("skipped operand or destination changed".into());
    }
    Ok(())
}

#[cli_test]
fn converts_big_endian_utf16_surrogate_pairs(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let mut source = vec![0xfe, 0xff];
    source.extend("log 🦀\r\nnext\n".encode_utf16().flat_map(u16::to_be_bytes));
    dir.cmd()
        .arg("-r")
        .write_stdin(source)
        .assert()
        .success()
        .stdout("log 🦀\r\nnext\r\n");
    Ok(())
}

#[cli_test]
fn control_bytes_after_a_carriage_return_still_identify_binary_input(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let file = dir.path().join("input");
    fs::write(&file, b"text\n\r\0tail")?;
    dir.cmd().args(["-q", "input"]).assert().success();
    if fs::read(file)? != b"text\n\r\0tail" {
        return Err("binary input changed".into());
    }
    Ok(())
}
