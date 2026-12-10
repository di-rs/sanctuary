use cli_testing::{TestContext, cli_test};
use std::fs;
cli_testing::readme_example!(0, "1:alpha\n3:alpha two\n");

#[cli_test]
fn file_discovery_and_ignore_rules(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    fs::create_dir(dir.path().join(".git"))?;
    fs::write(dir.path().join(".gitignore"), b"ignored.rs\n")?;
    for name in ["ok.rs", "ignored.rs", ".secret", "README"] {
        fs::write(dir.path().join(name), b"needle")?;
    }
    dir.cmd()
        .args(["--files", "-g", "*.rs", "."])
        .assert()
        .code(0)
        .stdout("./ignored.rs\n./ok.rs\n")
        .stderr("");
    dir.cmd()
        .args(["-l", "needle", "."])
        .assert()
        .code(0)
        .stdout("./README\n./ok.rs\n")
        .stderr("");
    Ok(())
}

#[cli_test]
fn keeps_lines_before_the_binary_boundary_for_files_and_pipes(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let data = b"match\nbinary\0match\nmatch\n";
    fs::write(dir.path().join("input"), data)?;
    dir.cmd()
        .args(["match", "input"])
        .assert()
        .code(0)
        .stdout("match\n")
        .stderr("");
    dir.cmd()
        .args(["match", "-"])
        .write_stdin(data.as_slice())
        .assert()
        .code(0)
        .stdout("match\n")
        .stderr("");
    Ok(())
}
