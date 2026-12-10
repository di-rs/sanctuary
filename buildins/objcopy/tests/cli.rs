use cli_testing::{TestContext, cli_test};
use std::fs;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[cli_test]
fn readme_example(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    dir.copy_input("sample.elf", "buildins/objcopy/tests/inputs/sample.elf")?;
    dir.readme_cmd()?.assert().success().stdout("").stderr("");
    if fs::read(dir.path().join("data.bin"))? != 17_u32.to_le_bytes() {
        return Err("wrong section bytes".into());
    }
    Ok(())
}

#[cli_test]
fn both_forms_match_independent_section_bytes(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    dir.copy_input("sample.elf", "in.o")?;
    for (args, file) in [
        (vec!["-O", "binary", "-j", ".text", "in.o", "flat"], "flat"),
        (vec!["--dump-section", ".text=dump", "in.o"], "dump"),
    ] {
        cx.cmd()
            .current_dir(dir.path())
            .args(args)
            .assert()
            .success()
            .stdout("")
            .stderr("");
        if fs::read(dir.path().join(file))? != include_bytes!("inputs/native-text.bin").as_slice() {
            return Err("extracted section differs from LLVM".into());
        }
    }
    Ok(())
}

#[cli_test]
fn preserves_files_on_errors_and_replaces_only_with_force(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    let original = dir.copy_input("sample.elf", "in.o")?;
    let dst = dir.path().join("out");
    fs::write(&dst, b"keep")?;
    for args in [
        vec!["-O", "binary", "-j", ".text", "in.o", "out"],
        vec!["--force", "--dump-section", ".absent=out", "in.o"],
        vec!["--force", "in.o", "in.o"],
    ] {
        cx.cmd().current_dir(dir.path()).args(args).assert().code(1);
        if fs::read(&dst)? != b"keep"
            || fs::read(&original)? != include_bytes!("inputs/sample.elf").as_slice()
        {
            return Err("backup or input changed".into());
        }
    }
    cx.cmd()
        .current_dir(dir.path())
        .args(["--force", "in.o", "out"])
        .assert()
        .success();
    if fs::read(&dst)? != fs::read(original)? {
        return Err("full object differs".into());
    }
    Ok(())
}

#[cli_test]
fn linked_sections_use_load_addresses_and_zero_fill(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    dir.copy_input("sections.elf", "sections.elf")?;
    cx.cmd()
        .current_dir(dir.path())
        .args(["-O", "binary", "sections.elf", "image"])
        .assert()
        .success();
    if fs::read(dir.path().join("image"))? != include_bytes!("inputs/sections.bin").as_slice() {
        return Err("flat image differs from native objcopy".into());
    }
    Ok(())
}
