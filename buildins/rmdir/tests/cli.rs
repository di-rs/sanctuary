use cli_testing::{TestContext, cli_test};
use std::fs;

type Result = std::result::Result<(), Box<dyn std::error::Error>>;

cli_testing::readme_example!(0, "");

#[cli_test]
fn parents_stop_at_a_nonempty_directory(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    fs::create_dir_all(dir.path().join("top/middle/leaf"))?;
    fs::write(dir.path().join("top/keep"), b"keep")?;
    dir.cmd()
        .args(["-p", "top/middle/leaf"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains("top"));
    if !dir.path().join("top/keep").is_file() || dir.path().join("top/middle").exists() {
        return Err("only the empty suffix of the directory chain should be removed".into());
    }
    dir.cmd()
        .args(["--ignore-fail-on-non-empty", "top"])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    Ok(())
}

#[cli_test]
fn processes_other_operands_after_failure(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    fs::create_dir(dir.path().join("-empty"))?;
    dir.cmd()
        .args(["--", "missing", "-empty"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains("missing"));
    if dir.path().join("-empty").exists() {
        return Err("later operand was left behind".into());
    }
    Ok(())
}
