use cli_testing::{TestContext, cli_test};
use std::{fs, process::Command};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[cli_test]
fn readme_example(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    dir.readme_cmd()?.assert().success().stdout("").stderr("");
    let dest = dir.path().join("native");
    fs::create_dir(&dest)?;
    let result = Command::new("/usr/bin/cpio")
        .current_dir(&dest)
        .args(["-i", "--quiet", "-F"])
        .arg(dir.path().join("bundle.cpio"))
        .output()?;
    if !result.status.success() || fs::read(dest.join("status.txt"))? != b"ready\n" {
        return Err("native cpio failed to decode README archive".into());
    }
    Ok(())
}

#[cli_test]
fn upstream_file_list_is_restored_only_to_new_files(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    let fixture = include_bytes!("inputs/reference.cpio");
    cx.cmd()
        .current_dir(dir.path())
        .args(["-id", "--quiet"])
        .write_stdin(fixture.as_slice())
        .assert()
        .success()
        .stderr("");
    let file = dir.path().join("nested/sample");
    if fs::read(&file)? != b"alpha\0\xff\nbeta\n" {
        return Err("member bytes differ".into());
    }
    fs::write(&file, b"keep")?;
    cx.cmd()
        .current_dir(dir.path())
        .args(["-id", "--quiet"])
        .write_stdin(fixture.as_slice())
        .assert()
        .code(2);
    if fs::read(&file)? != b"keep" {
        return Err("existing member changed".into());
    }
    Ok(())
}

#[cli_test]
fn accepts_nul_separated_input_and_rejects_short_data(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("line\nbreak"), b"data")?;
    cx.cmd()
        .current_dir(dir.path())
        .args(["-o0", "--quiet", "-F", "new.cpio"])
        .write_stdin(b"line\nbreak\0".as_slice())
        .assert()
        .success()
        .stdout("")
        .stderr("");
    let result = Command::new("/usr/bin/cpio")
        .current_dir(dir.path())
        .args(["-it", "--quiet", "-F", "new.cpio"])
        .output()?;
    if !result.status.success() || result.stdout != b"line\nbreak\n" {
        return Err("native cpio did not find the NUL-delimited filename".into());
    }
    cx.cmd()
        .current_dir(dir.path())
        .args(["-it", "--quiet"])
        .write_stdin(b"0707010001".as_slice())
        .assert()
        .code(2);
    Ok(())
}

#[cli_test]
fn crc_failures_leave_no_partial_file(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    let fixture = include_bytes!("inputs/reference-crc.cpio");
    cx.cmd()
        .args(["-it", "--quiet"])
        .write_stdin(fixture.as_slice())
        .assert()
        .success()
        .stdout("nested/sample\n")
        .stderr("");
    let mut damaged = fixture.to_vec();
    let position = damaged
        .windows(5)
        .position(|s| s == b"alpha")
        .ok_or("missing reference data")?;
    *damaged.get_mut(position).ok_or("missing byte")? = b'A';
    cx.cmd()
        .current_dir(dir.path())
        .args(["-id", "--quiet"])
        .write_stdin(damaged)
        .assert()
        .code(2);
    if dir.path().join("nested/sample").exists() {
        return Err("incomplete member created after checksum failure".into());
    }
    Ok(())
}

#[cli_test]
fn redirected_archive_is_excluded_from_members(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("note"), "hello")?;
    let names = dir.path().join("names");
    fs::write(&names, "output.cpio\nnote\n")?;
    let archive = dir.path().join("output.cpio");
    let result = dir
        .std_command()
        .args(["-o", "--quiet"])
        .stdin(fs::File::open(names)?)
        .stdout(fs::File::create(&archive)?)
        .output()?;
    if result.status.code() != Some(0) || !result.stderr.is_empty() {
        return Err("could not write redirected archive".into());
    }
    dir.cmd()
        .args(["-it", "--quiet", "-F"])
        .arg(archive)
        .assert()
        .code(0)
        .stdout("note\n")
        .stderr("");
    Ok(())
}

#[cli_test]
fn restores_mode_after_children_and_late_directory_headers(cx: &TestContext) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let dir = cx.workspace()?;
    let fixture = include_bytes!("inputs/private-directories.cpio");
    for name in ["fresh", "existing"] {
        let root = dir.path().join(name);
        fs::create_dir(&root)?;
        if name == "existing" {
            fs::create_dir(root.join("private"))?;
            fs::set_permissions(root.join("private"), fs::Permissions::from_mode(0o755))?;
        }
        cx.cmd()
            .current_dir(&root)
            .args(["-id", "--quiet"])
            .write_stdin(fixture.as_slice())
            .assert()
            .success();
        for (path, mode) in [("private", 0o700), ("private/locked", 0o500)] {
            if fs::metadata(root.join(path))?.permissions().mode() & 0o777 != mode {
                return Err(format!("wrong mode for {path} in {name} tree").into());
            }
        }
        if fs::read(root.join("private/locked/note"))? != b"inside\n" {
            return Err("wrong bytes inside the private directory".into());
        }
        // Let the test harness remove the extracted read-only directory.
        fs::set_permissions(
            root.join("private/locked"),
            fs::Permissions::from_mode(0o700),
        )?;
    }
    Ok(())
}

#[cli_test]
fn named_archive_uses_create_and_replacement_permissions(cx: &TestContext) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let dir = cx.workspace()?;
    fs::write(dir.path().join("note"), b"record")?;
    let names = dir.path().join("names");
    fs::write(&names, "note\n")?;
    let archive = dir.path().join("out.cpio");
    for (mask, old, expected) in [
        ("022", None, 0o644),
        ("077", None, 0o600),
        ("077", Some(0o640), 0o640),
    ] {
        if let Some(mode) = old {
            fs::write(&archive, b"prior")?;
            fs::set_permissions(&archive, fs::Permissions::from_mode(mode))?;
        }
        let result = Command::new("/bin/sh")
            .current_dir(dir.path())
            .args(["-c", r#"umask "$1"; shift; exec "$@""#, "sh", mask])
            .arg(cx.std_command().get_program())
            .args(["-o", "--quiet", "-F", "out.cpio"])
            .stdin(fs::File::open(&names)?)
            .output()?;
        if result.status.code() != Some(0)
            || !result.stdout.is_empty()
            || !result.stderr.is_empty()
            || fs::metadata(&archive)?.permissions().mode() & 0o777 != expected
        {
            return Err(format!("named archive failed to retain mode {expected:o}").into());
        }
        dir.cmd()
            .args(["-it", "--quiet", "-F", "out.cpio"])
            .assert()
            .code(0)
            .stdout("note\n")
            .stderr("");
        fs::remove_file(&archive)?;
    }
    Ok(())
}
