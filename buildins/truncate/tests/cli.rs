use cli_testing::{TestContext, cli_test};
use std::fs;

type Result = std::result::Result<(), Box<dyn std::error::Error>>;

#[cli_test]
fn readme_example(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    dir.readme_cmd()?.assert().code(0).stdout("").stderr("");
    if fs::read(dir.path().join("example"))? != b"abc" {
        return Err("unexpected filesystem result".into());
    }
    Ok(())
}

#[cli_test]
fn adjusts_the_open_files_length_and_preserves_surviving_bytes(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    let file = dir.path().join("-file");
    fs::write(&file, b"abcde")?;
    for (size, expected) in [
        ("+3", 8),
        ("%3", 9),
        ("/4", 8),
        ("<4", 4),
        (">6", 6),
        ("-20", 0),
        ("1KiB", 1024),
        ("1KB", 1000),
    ] {
        dir.cmd()
            .args(["-s", size, "--", "-file"])
            .assert()
            .code(0)
            .stdout("")
            .stderr("");
        if fs::metadata(&file)?.len() != expected {
            return Err(format!(
                "expected {:?}, got {:?}",
                expected,
                fs::metadata(&file)?.len()
            )
            .into());
        }
        if size == "+3" && fs::read(&file)? != b"abcde\0\0\0" {
            return Err("extension changed existing bytes or left nonzero contents".into());
        }
    }
    Ok(())
}

#[cli_test]
fn reference_missing_files_and_per_operand_errors(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("ref"), b"abcd")?;
    dir.cmd()
        .args(["-c", "-s", "4", "missing"])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    if dir.path().join("missing").exists() {
        return Err("expected missing file".into());
    }
    dir.cmd()
        .args(["-s", "2", "-r", "ref", "bad"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains("relative"));
    if dir.path().join("bad").exists() {
        return Err("expected missing file".into());
    }
    dir.cmd()
        .args(["-r", "ref", "-s", "+2", "no/dir", "created"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains("no/dir"));
    if fs::metadata(dir.path().join("created"))?.len() != 6 {
        return Err("unexpected filesystem result".into());
    }
    dir.cmd()
        .args(["-s", "%0", "created"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains("invalid size"));
    if fs::metadata(dir.path().join("created"))?.len() != 6 {
        return Err("unexpected filesystem result".into());
    }
    Ok(())
}
