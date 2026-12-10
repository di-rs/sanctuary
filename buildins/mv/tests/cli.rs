use cli_testing::{TestContext, cli_test};
use std::{
    fs,
    os::unix::fs::{MetadataExt, symlink},
    path::Path,
};

type Result = std::result::Result<(), Box<dyn std::error::Error>>;

#[cli_test]
fn readme_example(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    dir.readme_cmd()?.assert().code(0).stdout("").stderr("");
    let work = fs::read_dir(dir.path())?
        .next()
        .transpose()?
        .ok_or("example directory missing")?
        .path();
    if fs::read(work.join("final"))? != b"contents" || work.join("draft").exists() {
        return Err("rename failed to move the original contents".into());
    }
    Ok(())
}

#[cli_test]
fn aliases_of_source_are_preserved(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("source"), b"keep")?;
    fs::hard_link(dir.path().join("source"), dir.path().join("alias"))?;
    symlink("source", dir.path().join("link"))?;
    for paths in [
        ["source", "source"],
        ["source", "alias"],
        ["link", "source"],
    ] {
        dir.cmd()
            .args(paths)
            .assert()
            .code(1)
            .stdout("")
            .stderr(predicates::str::contains("same file"));
    }
    if fs::read(dir.path().join("source"))? != b"keep"
        || fs::read_link(dir.path().join("link"))? != Path::new("source")
    {
        return Err("source or symlink changed".into());
    }
    Ok(())
}

#[cli_test]
fn no_clobber_and_replace_move_the_entry(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("a"), b"new")?;
    fs::write(dir.path().join("b"), b"old")?;
    dir.cmd()
        .args(["-n", "missing", "b"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains("missing"));
    let inode = fs::metadata(dir.path().join("a"))?.ino();
    dir.cmd()
        .args(["-n", "a", "b"])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    if fs::read(dir.path().join("b"))? != b"old" {
        return Err("existing destination overwritten".into());
    }
    dir.cmd()
        .args(["-f", "a", "b"])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    if dir.path().join("a").exists() || fs::metadata(dir.path().join("b"))?.ino() != inode {
        return Err("destination must have the source inode".into());
    }
    Ok(())
}

#[cli_test]
fn attempts_multiple_sources_and_moves_dangling_links(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    fs::create_dir(dir.path().join("out"))?;
    symlink("absent", dir.path().join("-link"))?;
    dir.cmd()
        .args(["--", "missing", "-link", "out"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains("missing"));
    if fs::symlink_metadata(dir.path().join("-link")).is_ok()
        || fs::read_link(dir.path().join("out/-link"))? != Path::new("absent")
    {
        return Err("later symlink operand was not moved intact".into());
    }
    Ok(())
}

#[cli_test]
fn colliding_source_names_preserve_the_first_destination(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    for directory in ["first", "second", "output"] {
        fs::create_dir(dir.path().join(directory))?;
    }
    fs::write(dir.path().join("first/name"), b"keep")?;
    fs::write(dir.path().join("second/name"), b"second")?;
    dir.cmd()
        .args(["first/name", "second/name", "output"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains("output/name"));
    if fs::read(dir.path().join("output/name"))? != b"keep"
        || fs::read(dir.path().join("second/name"))? != b"second"
    {
        return Err("a colliding operand replaced an earlier destination".into());
    }
    Ok(())
}
