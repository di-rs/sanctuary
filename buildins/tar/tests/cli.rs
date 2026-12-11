use cli_testing::{TestContext, cli_test};
use std::{fs, io, process::Command};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[cli_test]
fn readme_example(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    dir.readme_cmd()?.assert().success().stdout("").stderr("");
    let output = Command::new("/usr/bin/tar")
        .arg("-xzOf")
        .arg(dir.path().join("bundle.tar.gz"))
        .arg("status.txt")
        .output()?;
    if !output.status.success() || output.stdout != b"ready\n" {
        return Err("system tar could not read the gzip archive".into());
    }
    Ok(())
}

#[cli_test]
fn extracts_upstream_archive_without_overwriting(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    let input = include_bytes!("inputs/reference.tar");
    cx.cmd()
        .arg("-xf")
        .arg("-")
        .arg("-C")
        .arg(dir.path())
        .write_stdin(input.as_slice())
        .assert()
        .success()
        .stdout("")
        .stderr("");
    let file = dir.path().join("record.txt");
    if fs::read(&file)? != b"alpha\0\xff\nbeta\n" {
        return Err("unexpected extracted data".into());
    }
    fs::write(&file, b"retain")?;
    cx.cmd()
        .args(["-xf", "-", "-C"])
        .arg(dir.path())
        .write_stdin(input.as_slice())
        .assert()
        .code(2)
        .stdout("");
    if fs::read(&file)? != b"retain" {
        return Err("existing output changed".into());
    }
    Ok(())
}

#[cli_test]
fn reads_filter_and_fails_for_absent_member(cx: &TestContext) {
    let input = include_bytes!("inputs/reference.tar");
    cx.cmd()
        .args(["-tf", "-", "record.txt"])
        .write_stdin(input.as_slice())
        .assert()
        .success()
        .stdout("record.txt\n")
        .stderr("");
    cx.cmd()
        .args(["-tf", "-", "absent"])
        .write_stdin(input.as_slice())
        .assert()
        .code(2)
        .stdout("");
    cx.cmd()
        .args(["-tf", "-"])
        .write_stdin(b"bad".as_slice())
        .assert()
        .code(2);
}

#[cli_test]
fn creation_failure_keeps_existing_archive(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    let archive = dir.path().join("prior.tar");
    fs::write(&archive, b"retain")?;
    cx.cmd()
        .arg("-cf")
        .arg(&archive)
        .arg("-C")
        .arg(dir.path())
        .arg("absent")
        .assert()
        .code(2);
    if fs::read(archive)? != b"retain" {
        return Err(io::Error::other("existing archive changed").into());
    }
    Ok(())
}

#[cli_test]
fn directory_archives_exchange_with_native_tar(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    let tree = dir.path().join("source/tree");
    fs::create_dir_all(tree.join("empty"))?;
    fs::write(tree.join("sample"), b"body")?;
    let archive = dir.path().join("upstream.tar");
    let source = dir.path().join("source");
    let output = dir.path().join("output");
    fs::create_dir(&output)?;
    let status = Command::new("/usr/bin/tar")
        .env("COPYFILE_DISABLE", "1")
        .arg("-cf")
        .arg(&archive)
        .arg("-C")
        .arg(&source)
        .arg("tree")
        .status()?;
    if !status.success() {
        return Err("system tar could not create directory archive".into());
    }
    cx.cmd()
        .arg("-xf")
        .arg(&archive)
        .arg("-C")
        .arg(&output)
        .arg("tree")
        .assert()
        .success()
        .stderr("");
    if fs::read(output.join("tree/sample"))? != b"body" || !output.join("tree/empty").is_dir() {
        return Err("directory tree mismatch".into());
    }
    cx.cmd()
        .arg("-cf")
        .arg(&archive)
        .arg("-C")
        .arg(&source)
        .arg("tree")
        .assert()
        .success()
        .stderr("");
    let system = Command::new("/usr/bin/tar")
        .arg("-xOf")
        .arg(&archive)
        .arg("tree/sample")
        .output()?;
    if !system.status.success() || system.stdout != b"body" {
        return Err("system tar could not read nested member".into());
    }
    Ok(())
}

#[cli_test]
fn redirected_archive_is_excluded_from_directory(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    fs::create_dir(dir.path().join("tree"))?;
    fs::write(dir.path().join("tree/note"), "hello")?;
    let archive = dir.path().join("tree/output.tar");
    let result = dir
        .std_command()
        .args(["-cf", "-", "tree"])
        .stdout(fs::File::create(&archive)?)
        .output()?;
    if result.status.code() != Some(0) || !result.stderr.is_empty() {
        return Err("could not write redirected archive".into());
    }
    dir.cmd()
        .arg("-tf")
        .arg(archive)
        .assert()
        .code(0)
        .stdout("tree\ntree/note\n")
        .stderr("");
    Ok(())
}

#[cli_test]
fn restores_mode_after_children_and_late_directory_headers(cx: &TestContext) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let dir = cx.workspace()?;
    let fixture = include_bytes!("inputs/private-directories.tar");
    for name in ["fresh", "existing"] {
        let root = dir.path().join(name);
        fs::create_dir(&root)?;
        if name == "existing" {
            fs::create_dir(root.join("private"))?;
            fs::set_permissions(root.join("private"), fs::Permissions::from_mode(0o755))?;
        }
        cx.cmd()
            .current_dir(&root)
            .args(["-xf", "-"])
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
fn extracts_regular_files_with_the_callers_umask(cx: &TestContext) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let dir = cx.workspace()?;
    let source = dir.path().join("source");
    let dest = dir.path().join("dest");
    fs::create_dir(&source)?;
    fs::create_dir(&dest)?;
    for (name, mode) in [("report", 0o666), ("script", 0o755)] {
        let file = source.join(name);
        fs::write(&file, b"record")?;
        fs::set_permissions(file, fs::Permissions::from_mode(mode))?;
    }
    let archive = dir.path().join("modes.tar");
    if !Command::new("/usr/bin/tar")
        .current_dir(source)
        .arg("-cf")
        .arg(&archive)
        .args(["report", "script"])
        .status()?
        .success()
    {
        return Err("could not create the reference tar file".into());
    }
    let candidate = cx.std_command();
    let status = Command::new("/bin/sh")
        .current_dir(&dest)
        .args(["-c", "umask 077; exec \"$@\"", "sh"])
        .arg(candidate.get_program())
        .arg("-xf")
        .arg(archive)
        .status()?;
    if !status.success() {
        return Err("could not extract regular files".into());
    }
    let mask = if uzers::get_effective_uid() == 0 {
        0
    } else {
        0o077
    };
    for (name, mode) in [("report", 0o666), ("script", 0o755)] {
        let file = dest.join(name);
        if fs::metadata(&file)?.permissions().mode() & 0o777 != mode & !mask
            || fs::read(file)? != b"record"
        {
            return Err(format!("wrong extracted mode or contents for {name}").into());
        }
    }
    Ok(())
}

#[cli_test]
fn restores_explicit_root_after_nested_members_under_owner_mask(cx: &TestContext) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let workspace = cx.workspace()?;
    let source = workspace.path().join("source");
    let nested = source.join("nested");
    fs::create_dir_all(&nested)?;
    fs::set_permissions(&source, fs::Permissions::from_mode(0o700))?;
    fs::set_permissions(&nested, fs::Permissions::from_mode(0o775))?;
    fs::write(nested.join("note"), b"ordinary data")?;
    fs::set_permissions(nested.join("note"), fs::Permissions::from_mode(0o644))?;
    let archive = workspace.path().join("root.tar");
    if !Command::new("/usr/bin/tar")
        .current_dir(&source)
        .env("COPYFILE_DISABLE", "1")
        .arg("-cf")
        .arg(&archive)
        .arg(".")
        .status()?
        .success()
    {
        return Err("could not create the reference tar file".into());
    }
    let candidate = cx.std_command();
    for mask in [0o022, 0o400] {
        let dest = workspace.path().join(format!("destination-{mask:o}"));
        fs::create_dir(&dest)?;
        fs::set_permissions(&dest, fs::Permissions::from_mode(0o755))?;
        let mut shell = Command::new("/bin/sh");
        if mask & 0o600 != 0
            && let Some(template) =
                std::env::var_os("LLVM_PROFILE_FILE").map(std::path::PathBuf::from)
            && template.extension().is_some_and(|ext| ext == "profraw")
            && let Some(parent) = template.parent()
        {
            // LLVM must reopen this profile after tar exits under the caller’s umask.
            let profile = tempfile::Builder::new()
                .prefix("tar-umask-")
                .suffix(".profraw")
                .tempfile_in(std::env::current_dir()?.join(parent))?;
            let (_, path) = profile.keep()?;
            shell.env("LLVM_PROFILE_FILE", path);
        }
        let output = shell
            .current_dir(&dest)
            .args(["-c", "umask \"$1\"; shift; exec \"$@\"", "sh"])
            .arg(format!("{mask:o}"))
            .arg(candidate.get_program())
            .arg("-xf")
            .arg(&archive)
            .output()?;
        let result_mode = fs::metadata(&dest)?.permissions().mode() & 0o777;
        fs::set_permissions(&dest, fs::Permissions::from_mode(0o700))?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).into_owned().into());
        }
        let effective = if uzers::get_effective_uid() == 0 {
            0
        } else {
            mask
        };
        if result_mode != 0o700 & !effective {
            return Err(
                format!("wrong extraction root mode {result_mode:o} under umask {mask:o}").into(),
            );
        }
        let child = dest.join("nested");
        let child_mode = fs::metadata(&child)?.permissions().mode() & 0o777;
        fs::set_permissions(&child, fs::Permissions::from_mode(0o700))?;
        if child_mode != 0o775 & !effective {
            return Err(format!("wrong child mode {child_mode:o} under umask {mask:o}").into());
        }
        let note = child.join("note");
        let note_mode = fs::metadata(&note)?.permissions().mode() & 0o777;
        fs::set_permissions(&note, fs::Permissions::from_mode(0o600))?;
        if note_mode != 0o644 & !effective || fs::read(&note)? != b"ordinary data" {
            return Err(format!("wrong file mode or contents under umask {mask:o}").into());
        }
        fs::remove_dir_all(&child)?;
    }
    Ok(())
}

#[cli_test]
fn named_archive_uses_create_mode_and_retains_existing_access(cx: &TestContext) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let dir = cx.workspace()?;
    fs::write(dir.path().join("note"), b"record")?;
    let candidate = cx.std_command();
    let archive = dir.path().join("archive.tar");
    for (mask, existing, wanted) in [
        ("022", None, 0o644),
        ("077", None, 0o600),
        ("077", Some(0o640), 0o640),
    ] {
        if let Some(mode) = existing {
            fs::write(&archive, b"old archive")?;
            fs::set_permissions(&archive, fs::Permissions::from_mode(mode))?;
        }
        let output = Command::new("/bin/sh")
            .current_dir(dir.path())
            .args(["-c", r#"umask "$1"; shift; exec "$@""#, "sh", mask])
            .arg(candidate.get_program())
            .args(["-cf", "archive.tar", "note"])
            .output()?;
        if !output.status.success() || !output.stdout.is_empty() || !output.stderr.is_empty() {
            return Err(format!("archive creation with mask {mask} failed: {output:?}").into());
        }
        let mode = fs::metadata(&archive)?.permissions().mode() & 0o777;
        if mode != wanted {
            return Err(
                format!("archive mode {mode:o}, expected {wanted:o} with mask {mask}").into(),
            );
        }
        let upstream = Command::new("/usr/bin/tar")
            .arg("-xOf")
            .arg(&archive)
            .arg("note")
            .output()?;
        if !upstream.status.success() || upstream.stdout != b"record" {
            return Err("system tar could not read the produced archive".into());
        }
        fs::remove_file(&archive)?;
    }
    Ok(())
}
