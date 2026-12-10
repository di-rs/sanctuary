use cli_testing::{TestContext, cli_test};
use std::{fs, process::Command};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const HEADER: &str = "   text\t   data\t    bss\t    dec\t    hex\tfilename\n";
const SIZES: &str = "     41\t      4\t      4\t     49\t     31\t";

#[cli_test]
fn readme_example(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    let name = "buildins/size/tests/inputs/sample.elf";
    dir.copy_input("sample.elf", name)?;
    dir.readme_cmd()?
        .assert()
        .success()
        .stdout(format!("{HEADER}{SIZES}{name}\n"))
        .stderr("");
    Ok(())
}

#[cli_test]
fn number_bases_and_totals_match_independent_size(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    let input = dir.copy_input("sample.elf", "sample.o")?;
    let reference = if cfg!(target_os = "macos") {
        "/Library/Developer/CommandLineTools/usr/bin/llvm-size"
    } else {
        "/usr/bin/size"
    };
    for flags in ["-B", "-d", "-o", "-x", "-t"] {
        let result = Command::new(reference).arg(flags).arg(&input).output()?;
        if !result.status.success() {
            return Err("native size failed".into());
        }
        cx.cmd()
            .arg(flags)
            .arg(&input)
            .assert()
            .success()
            .stdout(result.stdout)
            .stderr("");
    }
    Ok(())
}

#[cli_test]
fn reports_invalid_objects_and_continues(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    dir.copy_input("sample.elf", "sample.o")?;
    fs::write(dir.path().join("bad.o"), b"not an object")?;
    cx.cmd()
        .current_dir(dir.path())
        .args(["bad.o", "sample.o"])
        .assert()
        .code(1)
        .stdout(format!("{HEADER}{SIZES}sample.o\n"));
    Ok(())
}
