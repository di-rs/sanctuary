use cli_testing::{TestContext, cli_test};
use std::fs;

#[cli_test]
fn lists_empty_directories_and_reports_missing_operands(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let w = cx.workspace()?;
    fs::create_dir(w.path().join("empty"))?;
    fs::write(w.path().join("empty/.hidden"), b"data")?;
    w.cmd()
        .arg("empty")
        .assert()
        .success()
        .stdout("")
        .stderr("");
    w.cmd().arg("missing").assert().failure();
    Ok(())
}

#[cfg(target_os = "linux")]
#[cli_test]
fn reports_linux_flag_columns(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let w = cx.workspace()?;
    let p = w.path().join("sample");
    fs::write(&p, b"")?;
    let bits = cli_fileattrs::flags::read(&p)?;
    w.cmd()
        .args(["-d", "sample"])
        .assert()
        .success()
        .stdout(format!("{} sample\n", cli_fileattrs::flags::display(bits)));
    Ok(())
}

#[cli_test]
fn readme_example(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let w = cx.workspace()?;
    #[cfg(target_os = "linux")]
    {
        let out = w.readme_cmd()?.assert().success().stderr("");
        if !out.get_output().stdout.ends_with(b" sample\n") {
            return Err("expected the selected file".into());
        }
    }
    #[cfg(not(target_os = "linux"))]
    w.readme_cmd()?.assert().failure().stdout("");
    Ok(())
}
