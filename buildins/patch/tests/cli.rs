use cli_testing::{TestContext, cli_test};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
};

cli_testing::readme_example!(0, "new\n");

const CREATE: &str = "--- /dev/null\n+++ b/build/log\n@@ -0,0 +1,2 @@\n+ready\n+done\n";
const CHANGE: &str = "--- a/build/log\n+++ b/build/log\n@@ -1,2 +1,2 @@\n ready\n-done\n+sent\n";

#[cli_test]
fn creates_updates_reverses_and_deletes_with_strip_and_dry_run(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let file = dir.path().join("build/log");
    dir.cmd()
        .args(["-s", "--dry-run", "-p1"])
        .write_stdin(CREATE)
        .assert()
        .success()
        .stdout("");
    if dir.path().join("build").exists() {
        return Err("dry run created a directory".into());
    }
    dir.cmd()
        .args(["-s", "-p1"])
        .write_stdin(CREATE)
        .assert()
        .success();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o751))?;
    dir.cmd()
        .args(["-s", "-p1"])
        .write_stdin(CHANGE)
        .assert()
        .success();
    if fs::read(&file)? != b"ready\nsent\n"
        || fs::metadata(&file)?.permissions().mode() & 0o777 != 0o751
    {
        return Err("patch changed mode or published unexpected content".into());
    }
    dir.cmd()
        .args(["-sR", "-p1"])
        .write_stdin(CHANGE)
        .assert()
        .success();
    dir.cmd()
        .args(["-sR", "-p1"])
        .write_stdin(CREATE)
        .assert()
        .success();
    if file.exists() {
        return Err("reverse creation did not remove the file".into());
    }
    Ok(())
}

#[cli_test]
fn failure_on_a_later_hunk_preserves_every_original(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let file = dir.path().join("first");
    fs::write(&file, b"old\n")?;
    fs::write(dir.path().join("second"), b"other\n")?;
    let changes = "--- a/first\n+++ b/first\n@@ -1 +1 @@\n-old\n+new\n--- a/second\n+++ b/second\n@@ -1 +1 @@\n-unexpected\n+changed\n";
    dir.cmd()
        .args(["-s", "-p1"])
        .write_stdin(changes)
        .assert()
        .code(1);
    if fs::read(file)? != b"old\n" || fs::read(dir.path().join("second"))? != b"other\n" {
        return Err("partial application escaped a failed hunk".into());
    }
    Ok(())
}

#[cli_test]
fn header_paths_cannot_escape_or_follow_symbolic_links(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let root = dir.path();
    fs::create_dir(root.join("checkout"))?;
    fs::create_dir(root.join("outside"))?;
    fs::write(root.join("outside/keep"), b"old\n")?;
    symlink("../outside", root.join("checkout/link"))?;
    symlink("../outside/keep", root.join("checkout/leaf"))?;
    for target in ["link/keep", "leaf", "../outside/keep"] {
        let diff = format!("--- a/{target}\n+++ b/{target}\n@@ -1 +1 @@\n-old\n+new\n");
        dir.cmd()
            .args(["-s", "-d", "checkout", "-p1"])
            .write_stdin(diff)
            .assert()
            .failure();
    }
    if fs::read(root.join("outside/keep"))? != b"old\n" || !root.join("checkout/leaf").is_symlink()
    {
        return Err("patch followed an untrusted path".into());
    }
    Ok(())
}

#[cli_test]
fn reverses_a_first_line_deletion_from_bsd_diff(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("job"), b"next\n")?;
    let changes = "--- a/job\n+++ b/job\n@@ -1 +1,0 @@\n-first\n";
    dir.cmd()
        .args(["-sR", "-p1", "-o", "-"])
        .write_stdin(changes)
        .assert()
        .success()
        .stdout("first\nnext\n");
    Ok(())
}
