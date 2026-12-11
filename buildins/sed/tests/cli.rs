cli_testing::readme_example!(0, "job: ready\njob: done\n");

use cli_testing::{TestContext, cli_test};
use std::{
    fs, io,
    os::unix::fs::{MetadataExt, PermissionsExt, chown},
};

#[cli_test]
fn in_place_edit_preserves_backup_bytes_and_permissions(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let path = dir.path().join("state");
    fs::write(&path, b"status=old\nkeep\n")?;
    if let Err(error) = chown(&path, Some(12345), Some(12346))
        && error.kind() != io::ErrorKind::PermissionDenied
    {
        return Err(error.into());
    }
    fs::set_permissions(&path, fs::Permissions::from_mode(0o6750))?;
    let original = fs::metadata(&path)?;
    dir.cmd()
        .args(["--in-place=.bak", "s/old/new/", "state"])
        .assert()
        .success();
    let backup = dir.path().join("state.bak");
    let edited = fs::metadata(&path)?;
    let saved = fs::metadata(&backup)?;
    if fs::read(path)? != b"status=new\nkeep\n" || fs::read(backup)? != b"status=old\nkeep\n" {
        return Err("in-place edit or backup contents differ".into());
    }
    if saved.ino() != original.ino() {
        return Err("backup did not retain the original inode".into());
    }
    for metadata in [edited, saved] {
        if (metadata.uid(), metadata.gid(), metadata.mode())
            != (original.uid(), original.gid(), original.mode())
        {
            return Err("in-place edit or backup metadata differ".into());
        }
    }
    Ok(())
}

#[cli_test]
fn script_arguments_preserve_order_across_sources(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("rules"), b"s/first/second/\n")?;
    dir.cmd()
        .args([
            "-e",
            "s/start/first/",
            "-f",
            "rules",
            "-e",
            "s/second/final/",
        ])
        .write_stdin("start")
        .assert()
        .success()
        .stdout("final");
    Ok(())
}

#[cli_test]
fn exits_with_a_live_writer_when_no_more_input_is_needed(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    use std::{
        io::Write,
        process::Stdio,
        thread,
        time::{Duration, Instant},
    };

    for (script, input) in [("1q;$p", &b"first\n"[..]), ("$!q", &b"first\nx"[..])] {
        let mut child = cx
            .std_command()
            .args(["-e", script])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let mut writer = child.stdin.take().ok_or("missing pipe")?;
        writer.write_all(input)?;
        let start = Instant::now();
        while child.try_wait()?.is_none() && start.elapsed() < Duration::from_secs(3) {
            thread::sleep(Duration::from_millis(10));
        }
        let exited = child.try_wait()?.is_some();
        drop(writer);
        let output = child.wait_with_output()?;
        if !exited
            || !output.status.success()
            || output.stdout != b"first\n"
            || !output.stderr.is_empty()
        {
            return Err(format!("{script} waited for EOF or emitted an unexpected result").into());
        }
    }
    Ok(())
}

#[cli_test]
fn quit_publishes_only_the_current_in_place_file(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("first"), b"one\ntwo\n")?;
    fs::write(dir.path().join("second"), b"three\nfour\n")?;
    dir.cmd()
        .args([
            "--in-place=.bak",
            "-e",
            "1q;$p",
            "first",
            "second",
            "absent",
        ])
        .assert()
        .success()
        .stdout("")
        .stderr("");
    if fs::read(dir.path().join("first"))? != b"one\n"
        || fs::read(dir.path().join("first.bak"))? != b"one\ntwo\n"
        || fs::read(dir.path().join("second"))? != b"three\nfour\n"
        || dir.path().join("second.bak").try_exists()?
    {
        return Err("quit failed to limit in-place updates to the current file".into());
    }
    Ok(())
}

#[cfg(target_os = "linux")]
#[cli_test]
fn in_place_edits_retain_source_access_acls(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    use xattr::FileExt;
    let dir = cx.workspace()?;
    let root = dir.path();
    let access = "system.posix_acl_access";
    let acl = include_bytes!("inputs/access.acl");
    let plain = root.join("plain");
    let named = root.join("named");
    for path in [&plain, &named] {
        fs::write(path, b"old\n")?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o640))?;
    }
    let directory = fs::File::open(root)?;
    if let Err(error) = directory.set_xattr("system.posix_acl_default", acl) {
        if error.kind() == io::ErrorKind::Unsupported {
            return Ok(());
        }
        return Err(error.into());
    }
    fs::File::open(&named)?.set_xattr(access, acl)?;
    dir.cmd()
        .args(["--in-place=.bak", "s/old/new/", "plain", "named"])
        .assert()
        .success();
    for (name, expected) in [("plain", None), ("named", Some(acl.as_slice()))] {
        for suffix in ["", ".bak"] {
            let path = root.join(format!("{name}{suffix}"));
            if fs::File::open(path)?.get_xattr(access)?.as_deref() != expected {
                return Err("edited file or backup has a different access ACL".into());
            }
        }
    }
    Ok(())
}

#[cli_test]
fn rejects_descending_byte_ranges(cx: &TestContext) {
    for flags in [vec![], vec!["-E"]] {
        for script in [r"s/[\xff-\x80]/X/g", "s/[z-a]/X/g"] {
            cx.cmd()
                .args(&flags)
                .arg(script)
                .write_stdin("record\n")
                .assert()
                .code(1)
                .stdout("");
        }
    }
}

#[cli_test]
fn missing_inputs_preserve_last_address_and_in_place_edits(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("first"), b"one\n")?;
    fs::write(dir.path().join("second"), b"two\n")?;
    #[cfg(unix)]
    {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
        dir.cmd()
            .args(["-n", "p"])
            .arg(OsStr::from_bytes(b"absent-\xff"))
            .arg("second")
            .assert()
            .code(2)
            .stdout("two\n")
            .stderr(&b"sed: can't read absent-\xff: No such file or directory\n"[..]);
    }
    dir.cmd()
        .args(["-n", "$p", "first", "missing", "second", "absent"])
        .assert()
        .code(2)
        .stdout("two\n")
        .stderr("sed: can't read missing: No such file or directory\nsed: can't read absent: No such file or directory\n");
    dir.cmd()
        .args(["--in-place=.bak", "s/o/O/g", "missing", "first", "second"])
        .assert()
        .code(2)
        .stdout("")
        .stderr("sed: can't read missing: No such file or directory\n");
    for (name, expected) in [
        ("first", &b"One\n"[..]),
        ("second", b"twO\n"),
        ("first.bak", b"one\n"),
        ("second.bak", b"two\n"),
    ] {
        if fs::read(dir.path().join(name))? != expected {
            return Err(format!("wrong contents after in-place editing in {name}").into());
        }
    }
    Ok(())
}

#[cli_test]
fn invalid_capture_references_leave_all_inputs_in_place(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let file = dir.path().join("original");
    fs::write(&file, b"foo\n")?;
    let inode = fs::metadata(&file)?.ino();
    for script in [r"s/foo/\1/", r"s/\(bar\)/\2/", r"s/foo/bar/;s/bar/\9/"] {
        let run = dir
            .cmd()
            .args(["--in-place=.bak", script, "original"])
            .assert()
            .code(1)
            .stdout("");
        if !String::from_utf8_lossy(&run.get_output().stderr).contains("invalid reference")
            || fs::read(&file)? != b"foo\n"
            || fs::metadata(&file)?.ino() != inode
            || dir.path().join("original.bak").try_exists()?
        {
            return Err(
                format!("invalid replacement in {script} was not rejected before editing").into(),
            );
        }
    }
    Ok(())
}
