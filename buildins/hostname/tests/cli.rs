use cli_testing::{TestContext, cli_test};
use std::{io, path::Path};

const REFERENCE: &str = "/bin/hostname";

#[cli_test]
fn readme_example(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let workspace = cx.workspace()?;
    workspace
        .readme_cmd()?
        .assert()
        .success()
        .stdout(cx.reference_stdout(Path::new(REFERENCE), &["-s"])?)
        .stderr("");
    Ok(())
}

#[cli_test]
fn matches_system_queries(cx: &TestContext) -> io::Result<()> {
    let cases: &[&[&str]] = &[&[], &["-s"]];
    for &args in cases {
        cx.cmd()
            .args(args)
            .assert()
            .success()
            .stdout(cx.reference_stdout(Path::new(REFERENCE), args)?)
            .stderr("");
    }
    Ok(())
}

#[cli_test]
fn rejects_setter(cx: &TestContext) {
    cx.cmd().arg("do-not-mutate").assert().code(2).stdout("");
}
