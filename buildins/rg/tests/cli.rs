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

#[cli_test]
fn redirected_output_identity_is_excluded_from_content_searches(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let output = dir.path().join("result");
    fs::write(&output, "seed\n")?;
    fs::hard_link(&output, dir.path().join("alias"))?;
    std::os::unix::fs::symlink("result", dir.path().join("link"))?;
    for path in ["result", "alias", "link", "-", "."] {
        let result = dir
            .std_command()
            .args(["-l", "seed", path])
            .stdin(fs::File::open(&output)?)
            .stdout(fs::OpenOptions::new().append(true).open(&output)?)
            .output()?;
        if result.status.code() != Some(1)
            || !result.stderr.is_empty()
            || fs::read(&output)? != b"seed\n"
        {
            return Err(format!("searched output alias {path}").into());
        }
    }

    fs::write(dir.path().join("input"), "seed\n")?;
    let result = dir
        .std_command()
        .args(["-l", "seed", "."])
        .stdout(fs::OpenOptions::new().append(true).open(&output)?)
        .output()?;
    if !result.status.success()
        || !result.stderr.is_empty()
        || fs::read(output)? != b"seed\n./input\n"
    {
        return Err("a distinct matching input must still be listed".into());
    }
    Ok(())
}
