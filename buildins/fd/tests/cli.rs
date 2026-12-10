use cli_testing::{TestContext, cli_test};
use std::{fs, os::unix::fs::symlink};
cli_testing::readme_example!(0, "project/main.rs\n");
#[cli_test]
fn respects_ignore_and_hidden_rules(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    fs::create_dir(dir.path().join(".git"))?;
    fs::write(dir.path().join(".gitignore"), b"cache\n")?;
    fs::write(dir.path().join(".fdignore"), b"generated.rs\n")?;
    for name in ["cache", "Main.rs", ".config", "generated.rs"] {
        fs::write(dir.path().join(name), b"x")?;
    }
    symlink("Main.rs", dir.path().join("source"))?;
    dir.cmd()
        .args(["-t", "l"])
        .assert()
        .code(0)
        .stdout("source\n")
        .stderr("");
    dir.cmd()
        .args(["-0", "main"])
        .assert()
        .code(0)
        .stdout(b"Main.rs\0".as_slice())
        .stderr("");
    dir.cmd()
        .args(["-q", "^cache$"])
        .assert()
        .code(1)
        .stdout("")
        .stderr("");
    dir.cmd()
        .args(["-qI", "^cache$"])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    dir.cmd()
        .args(["-e", "rs"])
        .assert()
        .code(0)
        .stdout("Main.rs\n")
        .stderr("");
    dir.cmd()
        .args(["-I", "-e", "rs"])
        .assert()
        .code(0)
        .stdout("Main.rs\ngenerated.rs\n")
        .stderr("");
    Ok(())
}
