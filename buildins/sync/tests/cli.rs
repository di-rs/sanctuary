use cli_testing::{TestContext, cli_test};
use std::fs;

cli_testing::readme_example!(0, "");

#[cli_test]
fn flushes_files_and_preserves_bytes(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let file = dir.path().join("fixture");
    fs::write(&file, [0, 255, 10])?;
    for options in [&[][..], &["-d"]] {
        cx.cmd()
            .args(options)
            .arg(&file)
            .assert()
            .success()
            .stdout("")
            .stderr("");
    }
    #[cfg(target_os = "linux")]
    cx.cmd()
        .arg("-f")
        .arg(&file)
        .assert()
        .success()
        .stdout("")
        .stderr("");
    if fs::read(&file)? != [0, 255, 10] {
        return Err("sync changed file contents".into());
    }
    let missing = dir.path().join("missing");
    let second = dir.path().join("second");
    let result = cx
        .cmd()
        .arg(&missing)
        .arg(&file)
        .arg(&second)
        .assert()
        .code(1)
        .stdout("");
    let errors = String::from_utf8_lossy(&result.get_output().stderr);
    if !errors.contains("missing") || !errors.contains("second") {
        return Err(format!("missing diagnostics: {errors}").into());
    }
    if missing.exists() || second.exists() {
        return Err("sync created a missing file".into());
    }
    Ok(())
}

#[cli_test]
fn flushes_a_write_only_file(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::fs::PermissionsExt;
    let dir = cx.workspace()?;
    let file = dir.path().join("write-only");
    fs::write(&file, b"saved bytes")?;
    fs::set_permissions(&file, fs::Permissions::from_mode(0o200))?;
    dir.cmd().arg(&file).assert().code(0).stdout("").stderr("");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600))?;
    if fs::read(file)? != b"saved bytes" {
        return Err("sync changed the write-only file".into());
    }
    Ok(())
}
