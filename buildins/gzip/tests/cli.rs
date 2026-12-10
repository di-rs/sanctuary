use cli_testing::{TestContext, cli_test};

#[path = "../../../utils/cli-compression/test-support.rs"]
mod support;

#[cfg(target_os = "macos")]
const REFERENCE: &str = "/usr/bin/gzip";
#[cfg(not(target_os = "macos"))]
const REFERENCE: &str = "/usr/bin/gzip";
const UPSTREAM: &[u8] = include_bytes!("inputs/reference.gz");

#[cli_test]
fn readme_example(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    support::readme(cx, ".gz", REFERENCE)
}

#[cli_test]
fn upstream_interoperability(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    support::exchange(cx, REFERENCE, UPSTREAM)
}

#[cli_test]
fn file_replacement_and_corruption(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    support::files(cx, ".gz", false, UPSTREAM)
}

#[cli_test]
fn preserves_multiply_linked_input_without_force(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    use std::{fs, os::unix::fs::MetadataExt};
    let dir = cx.workspace()?;
    let input = dir.path().join("input");
    let alias = dir.path().join("alias");
    fs::write(&input, b"record")?;
    fs::hard_link(&input, &alias)?;
    dir.cmd()
        .arg("input")
        .assert()
        .code(1)
        .stdout("")
        .stderr("gzip: input: input has multiple hard links; use --force to replace it\n");
    if fs::metadata(&input)?.ino() != fs::metadata(&alias)?.ino()
        || dir.path().join("input.gz").exists()
    {
        return Err("conversion changed a linked input without force".into());
    }
    dir.cmd()
        .args(["-f", "input"])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    if input.exists() || fs::read(alias)? != b"record" {
        return Err("forced conversion did not preserve the other link".into());
    }
    Ok(())
}
