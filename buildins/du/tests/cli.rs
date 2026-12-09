use cli_testing::{Command, TestContext, cli_test};
use std::fs;

cli_testing::readme_example!(0, "9\tsample\n");

#[cli_test]
fn summarize_counts_each_hard_link_once(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let ws = cx.workspace()?;
    let root = ws.path().join("tree");
    fs::create_dir(&root)?;
    fs::create_dir(root.join("child"))?;
    fs::write(root.join("child").join("a"), vec![1; 8192])?;
    fs::hard_link(root.join("child").join("a"), root.join("b"))?;
    let oracle = Command::new("/usr/bin/du")
        .current_dir(ws.path())
        .args(["-ks", "tree"])
        .assert()
        .code(0);
    ws.cmd()
        .args(["-ks", "tree"])
        .assert()
        .code(0)
        .stderr("")
        .stdout(oracle.get_output().stdout.clone());
    Ok(())
}

#[cli_test]
fn an_operand_already_counted_in_its_parent_is_skipped(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let ws = cx.workspace()?;
    fs::create_dir(ws.path().join("tree"))?;
    fs::write(ws.path().join("tree/data"), b"x")?;
    let result = ws.cmd().args(["-bs", "tree"]).assert().code(0);
    ws.cmd()
        .args(["-bs", "tree", "tree/data"])
        .assert()
        .code(0)
        .stderr("")
        .stdout(result.get_output().stdout.clone());
    Ok(())
}

#[cli_test]
fn long_help_describes_human_units(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let result = cx.cmd().arg("--help").assert().code(0).stderr("");
    if !String::from_utf8_lossy(&result.get_output().stdout).contains("--human-readable") {
        return Err("help must include the -h units option".into());
    }
    Ok(())
}
