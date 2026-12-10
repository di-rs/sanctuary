use cli_testing::{TestContext, cli_test};
use std::fs;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[cli_test]
fn readme_example(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    dir.copy_input("app.elf", "buildins/patchelf/tests/inputs/app.elf")?;
    dir.readme_cmd()?
        .assert()
        .success()
        .stdout("libfixture.so.1\n")
        .stderr("");
    Ok(())
}

#[cli_test]
fn removal_preserves_layout_and_unrelated_dynamic_entries(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    let original = dir.copy_input("app.elf", "app.elf")?;
    cx.cmd()
        .current_dir(dir.path())
        .args(["--remove-rpath", "--output", "clean.elf", "app.elf"])
        .assert()
        .success();
    let result = dir.path().join("clean.elf");
    if fs::read(&original)? != include_bytes!("inputs/app.elf").as_slice()
        || fs::metadata(&result)?.len() != fs::metadata(original)?.len()
    {
        return Err("input or ELF size changed".into());
    }
    for (flag, value) in [
        ("--print-rpath", "\n"),
        ("--print-needed", "libfixture.so.1\n"),
        ("--print-interpreter", "/lib64/ld-linux-x86-64.so.2\n"),
    ] {
        cx.cmd()
            .arg(flag)
            .arg(&result)
            .assert()
            .success()
            .stdout(value);
        cx.cmd()
            .arg(flag)
            .arg(dir.copy_input("upstream-clean.elf", "native.elf")?)
            .assert()
            .success()
            .stdout(value);
    }
    let clean = fs::read(&result)?;
    if clean != include_bytes!("inputs/upstream-clean.elf").as_slice() {
        return Err("patched bytes differ from independent patchelf output".into());
    }
    cx.cmd()
        .arg("--remove-rpath")
        .arg(&result)
        .assert()
        .success();
    if fs::read(result)? != clean {
        return Err("repeat removal changed the ELF".into());
    }
    Ok(())
}

#[cli_test]
fn malformed_dynamic_input_preserves_existing_output(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("bad"), b"not an ELF")?;
    fs::write(dir.path().join("out"), b"old")?;
    cx.cmd()
        .current_dir(dir.path())
        .args(["--remove-rpath", "--output", "out", "bad"])
        .assert()
        .code(1);
    if fs::read(dir.path().join("out"))? != b"old" {
        return Err("existing output changed".into());
    }
    Ok(())
}
