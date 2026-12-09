use cli_testing::{TestContext, cli_test};
use std::{
    ffi::OsStr,
    fs,
    os::unix::{ffi::OsStrExt, fs::PermissionsExt},
    path::Path,
};

type Result = std::result::Result<(), Box<dyn std::error::Error>>;

#[cli_test]
fn readme_example(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    let result = dir.readme_cmd()?.assert().code(0).stderr("");
    let bytes = result
        .get_output()
        .stdout
        .strip_suffix(b"\n")
        .ok_or("missing delimiter")?;
    if !bytes.starts_with(b"work.") || bytes.len() != 11 {
        return Err("output did not match the template".into());
    }
    let meta = fs::metadata(dir.path().join(OsStr::from_bytes(bytes)))?;
    if !meta.is_dir() || meta.permissions().mode() & 0o077 != 0 {
        return Err("expected a private directory".into());
    }
    Ok(())
}

#[cli_test]
fn creates_distinct_private_files_without_overwriting(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    fs::create_dir(dir.path().join("data"))?;
    for _ in 0..3 {
        let result = dir
            .cmd()
            .args(["-p", "data", "--suffix=.bin", "entry.XXXXXX"])
            .assert()
            .code(0)
            .stderr("");
        let bytes = result
            .get_output()
            .stdout
            .strip_suffix(b"\n")
            .ok_or("missing delimiter")?;
        if !bytes.starts_with(b"data/entry.") || !bytes.ends_with(b".bin") {
            return Err("output path has the wrong directory, prefix or suffix".into());
        }
        let path = dir.path().join(OsStr::from_bytes(bytes));
        let meta = fs::metadata(&path)?;
        if !meta.is_file() || meta.permissions().mode() & 0o077 != 0 {
            return Err("expected a private file".into());
        }
        fs::write(path, b"keep")?;
    }
    if fs::read_dir(dir.path().join("data"))?.count() != 3 {
        return Err("each creation must leave a distinct file".into());
    }
    Ok(())
}

#[cli_test]
fn no_operand_creates_file_inside_tmpdir(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    let result = dir
        .cmd()
        .env("TMPDIR", dir.path())
        .assert()
        .code(0)
        .stderr("");
    let bytes = result
        .get_output()
        .stdout
        .strip_suffix(b"\n")
        .ok_or("missing delimiter")?;
    let path = Path::new(OsStr::from_bytes(bytes));
    if path.parent() != Some(dir.path()) || !path.is_file() {
        return Err("expected a new file under TMPDIR".into());
    }
    Ok(())
}

#[cli_test]
fn preserves_opaque_bytes_in_templates(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    let probe = dir.path().join(OsStr::from_bytes(b"probe\xff"));
    if let Err(error) = fs::write(&probe, b"") {
        dir.cmd()
            .args([OsStr::new("-q"), OsStr::from_bytes(b"bad\xff.XXXX.log")])
            .assert()
            .code(1)
            .stdout("")
            .stderr("");
        if error.kind() == std::io::ErrorKind::PermissionDenied
            || error.kind() == std::io::ErrorKind::InvalidInput
        {
            return Ok(());
        }
        return Err(error.into());
    }
    let result = dir
        .cmd()
        .arg(OsStr::from_bytes(b"bad\xff.XXXX.log"))
        .assert()
        .code(0)
        .stderr("");
    let bytes = result
        .get_output()
        .stdout
        .strip_suffix(b"\n")
        .ok_or("missing delimiter")?;
    if !bytes.starts_with(b"bad\xff.")
        || !bytes.ends_with(b".log")
        || !dir.path().join(OsStr::from_bytes(bytes)).is_file()
    {
        return Err("created name did not preserve the template bytes".into());
    }
    Ok(())
}
