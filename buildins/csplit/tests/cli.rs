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

#[cli_test]
fn output_failure_removes_new_pieces_and_keeps_existing_entries(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let path = dir.path();
    fs::write(path.join("xx01"), b"previous")?;
    fs::write(path.join("target"), b"previous")?;
    std::os::unix::fs::symlink("target", path.join("xx02"))?;
    fs::create_dir(path.join("xx03"))?;
    dir.cmd()
        .args(["-", "2", "3", "4"])
        .write_stdin("a\nb\nc\nd\n")
        .assert()
        .failure();
    if path.join("xx00").try_exists()?
        || fs::read(path.join("xx01"))? != b"b\n"
        || fs::read_link(path.join("xx02"))? != std::path::Path::new("target")
        || fs::read(path.join("target"))? != b"c\n"
        || !path.join("xx03").is_dir()
    {
        return Err("failed output did not preserve the expected directory entries".into());
    }
    Ok(())
}

#[cli_test]
fn input_alias_is_preserved_when_an_earlier_new_piece_is_removed(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let path = dir.path();
    fs::write(path.join("input"), b"a\nb\n")?;
    fs::hard_link(path.join("input"), path.join("xx01"))?;
    dir.cmd().args(["input", "2"]).assert().failure();
    if path.join("xx00").try_exists()? || fs::read(path.join("xx01"))? != b"a\nb\n" {
        return Err("failed output removed the input alias or left a new piece".into());
    }
    Ok(())
}

#[cli_test]
fn invalid_collating_members_and_equivalence_range_endpoints_create_no_pieces(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    for pattern in [
        "/[[.ab.]]/",
        "/[[=ab=]]/",
        "/[[==]]/",
        "/[[=a=]-z]/",
        "/[a-[=z=]]/",
    ] {
        dir.cmd()
            .args(["-", pattern])
            .write_stdin("a\nz\n")
            .assert()
            .failure();
        if dir.path().join("xx00").try_exists()? {
            return Err(format!("invalid pattern {pattern} produced a piece").into());
        }
    }
    Ok(())
}
