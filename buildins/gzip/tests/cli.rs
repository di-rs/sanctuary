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

#[cli_test]
fn special_modes_skip_named_files_before_publication(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    use std::{fs, os::unix::fs::PermissionsExt};

    let dir = cx.workspace()?;
    let input = dir.path().join("record");
    let archive = dir.path().join("record.gz");
    fs::write(&input, b"record")?;
    for (mode, flags, warning) in [
        (0o4644, "-f", "is set-user-ID on execution - ignored"),
        (0o2644, "-f", "is set-group-ID on execution - ignored"),
        (0o1644, "-k", "has the sticky bit set - file ignored"),
    ] {
        fs::set_permissions(&input, fs::Permissions::from_mode(mode))?;
        dir.cmd()
            .args([flags, "record"])
            .assert()
            .code(2)
            .stdout("")
            .stderr(format!("gzip: record {warning}\n"));
        if archive.try_exists()? || fs::read(&input)? != b"record" {
            return Err("a skipped input or its destination changed".into());
        }
    }
    dir.cmd()
        .args(["-f", "record"])
        .assert()
        .success()
        .stderr("");
    if input.try_exists()? || fs::metadata(archive)?.permissions().mode() & 0o7777 != 0o644 {
        return Err("forced sticky-file conversion did not use ordinary permissions".into());
    }
    Ok(())
}

#[cfg(target_os = "linux")]
#[cli_test]
fn named_outputs_preserve_access_acls(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    support::access_acls(cx, ".gz")
}
