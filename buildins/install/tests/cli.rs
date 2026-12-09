use cli_testing::{TestContext, cli_test};
use std::{
    fs,
    os::unix::fs::{MetadataExt, symlink},
};

type Result = std::result::Result<(), Box<dyn std::error::Error>>;

#[cli_test]
fn readme_example(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    dir.readme_cmd()?.assert().success().stdout("").stderr("");
    let target = dir.path().join("bin/hello");
    if fs::read(&target)? != b"echo hi\n" {
        return Err("unexpected file contents".into());
    }
    if fs::metadata(target)?.mode() & 0o7777 != 0o755 {
        return Err("unexpected permissions".into());
    }
    Ok(())
}

#[cli_test]
fn replaces_links_without_modifying_their_previous_referent(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("src"), b"new")?;
    fs::write(dir.path().join("original"), b"old")?;
    symlink("original", dir.path().join("out"))?;
    dir.cmd()
        .args(["-m", "u=rw,go=", "src", "out"])
        .assert()
        .success();
    if fs::read(dir.path().join("original"))? != b"old" {
        return Err("unexpected file contents".into());
    }
    if fs::read(dir.path().join("out"))? != b"new" {
        return Err("unexpected file contents".into());
    }
    if fs::metadata(dir.path().join("out"))?.mode() & 0o7777 != 0o600 {
        return Err("unexpected permissions".into());
    }
    dir.cmd().args(["src", "src"]).assert().code(1);
    if fs::read(dir.path().join("src"))? != b"new" {
        return Err("unexpected file contents".into());
    }
    Ok(())
}

#[cli_test]
fn installs_multiple_sources_and_sets_only_requested_directory_modes(cx: &TestContext) -> Result {
    let d = cx.workspace()?;
    for f in ["one", "two"] {
        fs::write(d.path().join(f), f)?;
    }
    d.cmd()
        .args(["-d", "-m", "700", "share/bin"])
        .assert()
        .success();
    if fs::metadata(d.path().join("share"))?.mode() & 0o7777 != 0o755 {
        return Err("unexpected permissions".into());
    }
    if fs::metadata(d.path().join("share/bin"))?.mode() & 0o7777 != 0o700 {
        return Err("unexpected permissions".into());
    }
    d.cmd()
        .args(["-t", "share/bin", "one", "missing", "two"])
        .assert()
        .code(1);
    if fs::read(d.path().join("share/bin/one"))? != b"one" {
        return Err("unexpected file contents".into());
    }
    if fs::read(d.path().join("share/bin/two"))? != b"two" {
        return Err("unexpected file contents".into());
    }
    Ok(())
}

#[cli_test]
fn preserves_requested_times_and_leaves_destination_after_source_failure(
    cx: &TestContext,
) -> Result {
    use std::time::{Duration, SystemTime};

    let directory = cx.workspace()?;
    let source = directory.path().join("source");
    let output = directory.path().join("output");
    fs::write(&source, b"installed")?;
    let modified = SystemTime::UNIX_EPOCH
        .checked_add(Duration::from_secs(1_000_000))
        .ok_or("timestamp out of range")?;
    fs::File::open(&source)?.set_modified(modified)?;
    directory
        .cmd()
        .args(["-p", "source", "output"])
        .assert()
        .success();
    if fs::metadata(&output)?.modified()? != modified {
        return Err("timestamp changed".into());
    }
    directory.cmd().args(["missing", "output"]).assert().code(1);
    if fs::read(output)? != b"installed" {
        return Err("failed install changed the destination".into());
    }
    Ok(())
}
