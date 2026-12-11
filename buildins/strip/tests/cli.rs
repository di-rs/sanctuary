use cli_testing::{TestContext, cli_test};
use object::{Object, ObjectSection};
use std::{fs, path::Path};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn compare(path: &Path, expected: &[u8]) -> Result<()> {
    let bytes = fs::read(path)?;
    let out = object::File::parse(bytes.as_slice())?;
    let oracle = object::File::parse(expected)?;
    for name in [
        ".text",
        ".data",
        ".bss",
        ".debug_info",
        ".debug_line",
        ".symtab",
    ] {
        let actual = out.section_by_name(name);
        let wanted = oracle.section_by_name(name);
        if actual.is_some() != wanted.is_some() {
            return Err(format!("{name}: section presence differs").into());
        }
        if let (Some(actual), Some(wanted)) = (actual, wanted) {
            if name == ".text" {
                let shape = |(offset, relocation): (u64, object::Relocation)| {
                    (
                        offset,
                        relocation.kind(),
                        relocation.encoding(),
                        relocation.size(),
                        relocation.addend(),
                    )
                };
                if !actual
                    .relocations()
                    .map(shape)
                    .eq(wanted.relocations().map(shape))
                {
                    return Err("text relocation records differ".into());
                }
            }
            if name == ".symtab" {
                continue;
            }
            if actual.size() != wanted.size() || actual.data()? != wanted.data()? {
                return Err(format!("{name}: section bytes differ").into());
            }
        }
    }
    Ok(())
}

#[cli_test]
fn readme_example(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    dir.copy_input("debug.elf", "buildins/strip/tests/inputs/debug.elf")?;
    dir.readme_cmd()?.assert().success().stdout("").stderr("");
    compare(
        &dir.path().join("release.o"),
        include_bytes!("inputs/llvm-debug.elf"),
    )
}

#[cli_test]
fn inplace_results_match_llvm_and_preserve_permissions(cx: &TestContext) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let dir = cx.workspace()?;
    for (flag, oracle) in [
        ("-g", include_bytes!("inputs/llvm-debug.elf").as_slice()),
        ("-s", include_bytes!("inputs/llvm-all.elf").as_slice()),
    ] {
        let file = dir.copy_input("debug.elf", "work.o")?;
        fs::set_permissions(&file, fs::Permissions::from_mode(0o640))?;
        cx.cmd()
            .current_dir(dir.path())
            .args([flag, "work.o"])
            .assert()
            .success()
            .stdout("")
            .stderr("");
        compare(&file, oracle)?;
        if fs::metadata(file)?.permissions().mode() & 0o777 != 0o640 {
            return Err("mode changed".into());
        }
    }
    Ok(())
}

#[cli_test]
fn malformed_input_preserves_files(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("bad"), b"not an object")?;
    fs::write(dir.path().join("prior"), b"old")?;
    for args in [vec!["bad"], vec!["-o", "prior", "bad"]] {
        cx.cmd()
            .current_dir(dir.path())
            .args(args)
            .assert()
            .code(1)
            .stdout("");
        if fs::read(dir.path().join("bad"))? != b"not an object"
            || fs::read(dir.path().join("prior"))? != b"old"
        {
            return Err("failed rewrite changed a file".into());
        }
    }
    Ok(())
}

#[cli_test]
fn stripping_a_shared_object_keeps_exports_and_loadable_sections(cx: &TestContext) -> Result<()> {
    use object::ObjectSymbol;
    let dir = cx.workspace()?;
    let src = dir.copy_input("shared.elf", "lib.so")?;
    cx.cmd()
        .current_dir(dir.path())
        .args(["-s", "-o", "release.so", "lib.so"])
        .assert()
        .success();
    let old = fs::read(src)?;
    let new = fs::read(dir.path().join("release.so"))?;
    let before = object::File::parse(old.as_slice())?;
    let after = object::File::parse(new.as_slice())?;
    let externals = |file: &object::File<'_>| -> Result<Vec<(Vec<u8>, u64)>> {
        let mut values = Vec::new();
        for symbol in file.dynamic_symbols() {
            values.push((symbol.name_bytes()?.to_vec(), symbol.address()));
        }
        values.sort_unstable();
        Ok(values)
    };
    if externals(&after)? != externals(&before)?
        || after.section_by_name(".debug_info").is_some()
        || after.section_by_name(".symtab").is_some()
    {
        return Err("shared ELF export or section mismatch".into());
    }
    for name in [".text", ".data"] {
        let a = after
            .section_by_name(name)
            .ok_or("missing release section")?;
        let b = before
            .section_by_name(name)
            .ok_or("missing original section")?;
        if a.address() != b.address() || a.data()? != b.data()? {
            return Err("loadable bytes or addresses changed".into());
        }
    }
    Ok(())
}
