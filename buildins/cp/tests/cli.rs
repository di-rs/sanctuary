use cli_testing::{TestContext, cli_test};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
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
    if fs::read(work.join("copy"))? != b"source\0data" {
        return Err("binary content changed".into());
    }
    Ok(())
}

#[cli_test]
fn protects_same_inode_and_destination_aliases(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("source"), b"keep")?;
    fs::hard_link(dir.path().join("source"), dir.path().join("alias"))?;
    symlink("alias", dir.path().join("link"))?;
    symlink("missing", dir.path().join("dangling"))?;
    for dest in ["source", "alias", "link", "dangling"] {
        dir.cmd()
            .args(["source", dest])
            .assert()
            .code(1)
            .stdout("")
            .stderr(predicates::str::contains(dest));
    }
    if fs::read(dir.path().join("source"))? != b"keep" || dir.path().join("missing").exists() {
        return Err("an alias was truncated or a dangling target was created".into());
    }
    Ok(())
}

#[cli_test]
fn follows_links_for_regular_copies_and_preserves_existing_permissions(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("source"), b"new")?;
    fs::write(dir.path().join("dest"), b"previous")?;
    fs::set_permissions(dir.path().join("dest"), fs::Permissions::from_mode(0o600))?;
    symlink("source", dir.path().join("link"))?;
    dir.cmd()
        .args(["-n", "link", "dest"])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    if fs::read(dir.path().join("dest"))? != b"previous" {
        return Err("an existing destination was overwritten".into());
    }
    dir.cmd()
        .args(["link", "dest"])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    if fs::read(dir.path().join("dest"))? != b"new"
        || fs::metadata(dir.path().join("dest"))?.permissions().mode() & 0o777 != 0o600
    {
        return Err("existing file data or mode is incorrect".into());
    }
    Ok(())
}

#[cli_test]
fn recursively_preserves_links_and_rejects_self_descendants(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    fs::create_dir(dir.path().join("source"))?;
    fs::set_permissions(dir.path().join("source"), fs::Permissions::from_mode(0o700))?;
    fs::write(dir.path().join("source/document"), b"data")?;
    symlink("absent", dir.path().join("source/dangling"))?;
    dir.cmd()
        .args(["-r", "source", "source/nested"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains("itself"));
    dir.cmd()
        .args(["-R", "source", "copy"])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    if dir.path().join("source/nested").exists()
        || fs::read(dir.path().join("copy/document"))? != b"data"
        || fs::read_link(dir.path().join("copy/dangling"))? != Path::new("absent")
        || fs::metadata(dir.path().join("copy"))?.permissions().mode() & 0o077 != 0
    {
        return Err("recursive copy produced an incorrect tree".into());
    }
    Ok(())
}

#[cli_test]
fn attempts_multiple_sources_after_a_failure(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    fs::create_dir(dir.path().join("out"))?;
    fs::write(dir.path().join("-file"), b"b")?;
    dir.cmd()
        .args(["--", "missing", "-file", "out"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicates::str::contains("missing"));
    if fs::read(dir.path().join("out/-file"))? != b"b" {
        return Err("later operand was skipped".into());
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

#[cli_test]
fn recursively_copying_a_symlink_onto_its_target_preserves_both(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("source"), b"keep")?;
    fs::hard_link(dir.path().join("source"), dir.path().join("alias"))?;
    symlink("source", dir.path().join("link"))?;
    for dest in ["source", "alias"] {
        dir.cmd()
            .args(["-R", "link", dest])
            .assert()
            .code(1)
            .stdout("")
            .stderr(predicates::str::contains(dest));
        if fs::read(dir.path().join(dest))? != b"keep" {
            return Err("a symlink was copied over its own target".into());
        }
    }
    Ok(())
}

#[cli_test]
fn restores_wide_directory_trees_with_bounded_descriptors(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    let source = dir.path().join("source");
    fs::create_dir(&source)?;
    for index in 0..96 {
        let child = source.join(index.to_string());
        fs::create_dir(&child)?;
        fs::set_permissions(child, fs::Permissions::from_mode(0o555))?;
    }
    fs::write(source.join("payload"), b"bytes")?;
    cli_testing::command("/bin/sh", dir.path())
        .args([
            "-ec",
            "ulimit -n 48; exec \"$1\" -R source copy",
            "copy-test",
        ])
        .arg(cx.std_command().get_program())
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    let copied = dir.path().join("copy");
    for index in 0..96 {
        if fs::metadata(copied.join(index.to_string()))?
            .permissions()
            .mode()
            & 0o777
            != 0o555
        {
            return Err("a copied directory retained temporary permissions".into());
        }
    }
    if fs::read(copied.join("payload"))? != b"bytes" {
        return Err("file content changed during recursive copy".into());
    }
    Ok(())
}
