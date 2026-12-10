use cli_testing::{TestContext, cli_test};
use std::fs;

#[cli_test]
fn rejects_invalid_flag_without_changing_the_operand(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let w = cx.workspace()?;
    fs::write(w.path().join("sample"), b"data")?;
    for value in ["bad", "+?", "+e"] {
        w.cmd().args([value, "sample"]).assert().failure();
    }
    if fs::read(w.path().join("sample"))? != b"data" {
        return Err("invalid operation modified file data".into());
    }
    Ok(())
}

#[cfg(target_os = "linux")]
#[cli_test]
fn toggles_nodump_and_preserves_unrelated_flags(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let w = cx.workspace()?;
    let p = w.path().join("sample");
    fs::write(&p, b"")?;
    let before = cli_fileattrs::flags::read(&p)?;
    w.cmd().args(["+d", "sample"]).assert().success();
    if cli_fileattrs::flags::read(&p)? != before | 0x40 {
        return Err("failed to add only the nodump flag".into());
    }
    w.cmd().args(["-d", "sample"]).assert().success();
    if cli_fileattrs::flags::read(&p)? != before & !0x40 {
        return Err("failed to remove only the nodump flag".into());
    }
    Ok(())
}

#[cli_test]
fn readme_example(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let w = cx.workspace()?;
    #[cfg(target_os = "linux")]
    {
        w.readme_cmd()?.assert().success().stdout("").stderr("");
        if cli_fileattrs::flags::read(&w.path().join("sample"))? & 0x40 == 0 {
            return Err("nodump was not set".into());
        }
    }
    #[cfg(not(target_os = "linux"))]
    w.readme_cmd()?.assert().failure().stdout("");
    Ok(())
}
