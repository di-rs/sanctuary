use cli_testing::{TestContext, cli_test};
use std::fs;

cli_testing::readme_example!(0, "52757374\n");

#[cli_test]
fn patches_out_of_order_without_truncating(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("existing"), b"abcdefg")?;
    dir.cmd()
        .args(["-r", "-", "existing"])
        .write_stdin("00000004: 58\n00000001: 59\n")
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    if fs::read(dir.path().join("existing"))? != b"aYcdXfg" {
        return Err("unaddressed bytes changed".into());
    }
    Ok(())
}

#[cli_test]
fn seeks_back_from_the_end_of_a_file(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("sample"), b"abcdefg")?;
    dir.cmd()
        .args(["-p", "-s-3", "sample"])
        .assert()
        .code(0)
        .stdout("656667\n")
        .stderr("");
    Ok(())
}

#[cli_test]
fn restores_bits_into_a_pipe(cx: &TestContext) {
    cx.cmd()
        .args(["-r", "-b"])
        .write_stdin("00000000: 00000000 11111111 01000001  ...\n")
        .assert()
        .code(0)
        .stdout(vec![0, 255, 65])
        .stderr("");
}

#[cli_test]
fn restores_large_unwrapped_input(cx: &TestContext) {
    let input = "5265".repeat(9000);
    cx.cmd()
        .args(["-r", "-p"])
        .write_stdin(input)
        .assert()
        .code(0)
        .stdout("Re".repeat(9000))
        .stderr("");
}

#[cli_test]
fn rejects_invalid_layout_before_overwriting_output(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let path = dir.path().join("existing");
    fs::write(&path, b"preserve me")?;
    for options in [vec!["-c257"], vec!["-e", "-g3"]] {
        dir.cmd()
            .args(options)
            .args(["-", "existing"])
            .write_stdin("A")
            .assert()
            .code(1)
            .stdout("");
        if fs::read(&path)? != b"preserve me" {
            return Err("invalid layout truncated an existing output".into());
        }
    }
    Ok(())
}
