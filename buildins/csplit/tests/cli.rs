cli_testing::readme_example!(0, "6\n16\n");

use cli_testing::{TestContext, cli_test};
use std::fs;

#[cli_test]
fn split_on_each_marker_preserves_unterminated_bytes(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    dir.cmd()
        .args(["-s", "-n3", "-f", "part", "-", "/^MARK/", "{*}"])
        .write_stdin(b"first\nMARK\n\xff\nMARK final".to_vec())
        .assert()
        .success()
        .stdout("");
    if fs::read(dir.path().join("part000"))? != b"first\n"
        || fs::read(dir.path().join("part001"))? != b"MARK\n\xff\n"
        || fs::read(dir.path().join("part002"))? != b"MARK final"
    {
        return Err("unexpected output sections".into());
    }
    Ok(())
}

#[cli_test]
fn invalid_patterns_preserve_existing_output(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("xx00"), b"previous")?;
    dir.cmd()
        .args(["-", "2", "/missing/"])
        .write_stdin("first\nsecond\n")
        .assert()
        .failure();
    if fs::read(dir.path().join("xx00"))? != b"previous" {
        return Err("premature output write".into());
    }
    Ok(())
}

#[cli_test]
fn successive_regexes_advance_past_the_adjusted_boundary(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    dir.cmd()
        .args(["-", "/a/+1", "/b/"])
        .write_stdin("a\nb\na\nb\n")
        .assert()
        .success()
        .stdout("2\n4\n2\n");
    if fs::read(dir.path().join("xx00"))? != b"a\n"
        || fs::read(dir.path().join("xx01"))? != b"b\na\n"
        || fs::read(dir.path().join("xx02"))? != b"b\n"
    {
        return Err("incorrect sections after positive offset".into());
    }
    Ok(())
}
