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
