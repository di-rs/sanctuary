use cli_testing::{TestContext, cli_test};
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    path::Path,
    time::{Duration, UNIX_EPOCH},
};

type Result = std::result::Result<(), Box<dyn std::error::Error>>;

fn stamp(path: &Path, seconds: u64) -> Result {
    fs::File::open(path)?.set_modified(
        UNIX_EPOCH
            .checked_add(Duration::from_secs(seconds))
            .ok_or("timestamp out of range")?,
    )?;
    Ok(())
}

#[cli_test]
fn readme_example(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    dir.readme_cmd()?.assert().success();
    if fs::read(dir.path().join("snapshot"))? != b"ready\n" {
        return Err("unexpected copied data or metadata".into());
    }
    Ok(())
}

#[cli_test]
fn copies_contents_modes_timestamps_and_links(cx: &TestContext) -> Result {
    let d = cx.workspace()?;
    let p = d.path();
    fs::create_dir_all(p.join("src/lib"))?;
    fs::create_dir(p.join("dest"))?;
    fs::write(p.join("src/lib/file"), b"static\0data")?;
    fs::set_permissions(p.join("src/lib/file"), fs::Permissions::from_mode(0o641))?;
    stamp(&p.join("src/lib/file"), 1_000_000)?;
    symlink("lib/file", p.join("src/current"))?;
    let link_time = UNIX_EPOCH
        .checked_add(Duration::from_secs(2_000_000))
        .ok_or("timestamp out of range")?;
    fs::set_times_nofollow(
        p.join("src/current"),
        fs::FileTimes::new().set_modified(link_time),
    )?;
    d.cmd().args(["-rltp", "src/", "dest"]).assert().success();
    if fs::read(p.join("dest/lib/file"))? != b"static\0data" {
        return Err("unexpected copied data or metadata".into());
    }
    if fs::read_link(p.join("dest/current"))? != Path::new("lib/file") {
        return Err("symbolic link changed".into());
    }
    if fs::symlink_metadata(p.join("dest/current"))?.modified()? != link_time {
        return Err("symbolic link timestamp changed".into());
    }
    let copied = fs::metadata(p.join("dest/lib/file"))?;
    if copied.mode() & 0o777 != 0o641 {
        return Err("unexpected copied data or metadata".into());
    }
    if copied.mtime() != 1_000_000 {
        return Err("unexpected copied data or metadata".into());
    }
    d.cmd().args(["-rltp", "src", "dest"]).assert().success();
    if !p.join("dest/src/lib/file").is_file() {
        return Err("missing destination path".into());
    }
    Ok(())
}

#[cli_test]
fn respects_quick_checks_and_newer_destinations(cx: &TestContext) -> Result {
    let d = cx.workspace()?;
    let src = d.path().join("src");
    let dst = d.path().join("dst");
    fs::write(&src, b"new")?;
    fs::write(&dst, b"old")?;
    stamp(&src, 1_000_000)?;
    stamp(&dst, 1_000_000)?;
    d.cmd().args(["src", "dst"]).assert().success();
    if fs::read(&dst)? != b"old" {
        return Err("unexpected copied data or metadata".into());
    }
    stamp(&dst, 2_000_000)?;
    for option in ["-u", "-n", "--ignore-existing", "--size-only"] {
        d.cmd().args([option, "src", "dst"]).assert().success();
        if fs::read(&dst)? != b"old" {
            return Err("unexpected copied data or metadata".into());
        }
    }
    d.cmd().args(["-I", "src", "dst"]).assert().success();
    if fs::read(dst)? != b"new" {
        return Err("unexpected copied data or metadata".into());
    }
    Ok(())
}

#[cli_test]
fn protects_link_targets_and_rejects_overlapping_trees(cx: &TestContext) -> Result {
    let d = cx.workspace()?;
    let p = d.path();
    fs::create_dir(p.join("tree"))?;
    fs::write(p.join("tree/data"), b"copy")?;
    fs::write(p.join("outside"), b"keep")?;
    symlink("outside", p.join("dest"))?;
    d.cmd().args(["tree/data", "dest"]).assert().success();
    if fs::read(p.join("dest"))? != b"copy" {
        return Err("unexpected copied data or metadata".into());
    }
    if fs::read(p.join("outside"))? != b"keep" {
        return Err("unexpected copied data or metadata".into());
    }
    d.cmd()
        .args(["-r", "tree/", "tree/nested"])
        .assert()
        .code(23);
    if p.join("tree/nested").exists() {
        return Err("unexpected destination path".into());
    }
    Ok(())
}

#[cli_test]
fn distinguishes_anchored_and_basename_excludes(cx: &TestContext) -> Result {
    let d = cx.workspace()?;
    let p = d.path();
    fs::create_dir_all(p.join("src/sub"))?;
    for name in ["top", "sub/top", "sub/cache.tmp"] {
        fs::write(p.join("src").join(name), b"x")?;
    }
    d.cmd()
        .args([
            "-r",
            "--exclude",
            "/top",
            "--exclude",
            "*.tmp",
            "src/",
            "dst",
        ])
        .assert()
        .success();
    if !p.join("dst/sub/top").exists() {
        return Err("missing destination path".into());
    }
    if p.join("dst/top").exists() {
        return Err("unexpected destination path".into());
    }
    if p.join("dst/sub/cache.tmp").exists() {
        return Err("unexpected destination path".into());
    }
    Ok(())
}

#[cli_test]
fn directory_excludes_leave_files_with_the_same_name(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    let root = dir.path();
    fs::create_dir_all(root.join("src/nested/cache"))?;
    fs::write(root.join("src/nested/cache/data"), "excluded")?;
    fs::write(root.join("src/cache"), "keep")?;
    dir.cmd()
        .args(["-r", "--exclude", "cache/", "src/", "out"])
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    if fs::read(root.join("out/cache"))? != b"keep" || root.join("out/nested/cache").exists() {
        return Err("directory-only exclusion copied the wrong tree".into());
    }
    Ok(())
}

#[cli_test]
fn new_directories_inherit_source_access_after_the_receiver_umask(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    let root = dir.path();
    fs::create_dir_all(root.join("src/private/readonly"))?;
    fs::write(root.join("src/private/readonly/data"), b"copied")?;
    fs::set_permissions(root.join("src"), fs::Permissions::from_mode(0o777))?;
    fs::set_permissions(root.join("src/private"), fs::Permissions::from_mode(0o700))?;
    fs::set_permissions(
        root.join("src/private/readonly"),
        fs::Permissions::from_mode(0o555),
    )?;
    fs::create_dir(root.join("dst"))?;
    fs::set_permissions(root.join("dst"), fs::Permissions::from_mode(0o701))?;
    let result = std::process::Command::new("sh")
        .current_dir(root)
        .args(["-c", r#"umask 027; exec "$1" -r src/ dst"#, "sh"])
        .arg(cx.std_command().get_program())
        .output()?;
    let readonly = root.join("dst/private/readonly");
    let modes = ["dst", "dst/private", "dst/private/readonly"]
        .map(|name| fs::metadata(root.join(name)).map(|m| m.mode() & 0o777));
    // Make the test directories removable by an unprivileged test runner.
    fs::set_permissions(
        root.join("src/private/readonly"),
        fs::Permissions::from_mode(0o700),
    )?;
    if readonly.exists() {
        fs::set_permissions(&readonly, fs::Permissions::from_mode(0o700))?;
    }
    let [existing, private, masked] = modes;
    if !result.status.success()
        || (existing?, private?, masked?) != (0o701, 0o700, 0o550)
        || fs::read(readonly.join("data"))? != b"copied"
    {
        return Err("recursive transfer lost receiver or source directory permissions".into());
    }
    Ok(())
}

#[cli_test]
fn excludes_explicit_files_directories_and_links_before_creating_a_receiver(
    cx: &TestContext,
) -> Result {
    let dir = cx.workspace()?;
    let root = dir.path();
    fs::create_dir_all(root.join("tree/dir"))?;
    fs::write(root.join("tree/note.txt"), "keep")?;
    fs::write(root.join("tree/dir/child"), "keep")?;
    symlink("dir", root.join("tree/link"))?;
    for (name, pattern) in [
        ("note.txt", "*.txt"),
        ("note.txt", "/note.txt"),
        ("dir", "dir/"),
        ("link", "link"),
    ] {
        dir.cmd()
            .args(["-rl", "--exclude", pattern])
            .arg(root.join("tree").join(name))
            .arg("missing")
            .assert()
            .code(0)
            .stdout("")
            .stderr("");
        if root.join("missing").exists() {
            return Err("excluding the named operand created its receiver".into());
        }
    }
    fs::create_dir(root.join("existing"))?;
    fs::write(root.join("existing/note.txt"), "unchanged")?;
    dir.cmd()
        .args(["--exclude", "/note.txt", "tree/note.txt", "existing"])
        .assert()
        .code(0);
    if fs::read(root.join("existing/note.txt"))? != b"unchanged" {
        return Err("an excluded source replaced an existing file".into());
    }
    dir.cmd()
        .args(["-rl", "--exclude", "link/", "tree/link", "existing"])
        .assert()
        .code(0);
    if fs::read_link(root.join("existing/link"))? != Path::new("dir") {
        return Err("a directory-only filter excluded a symbolic link".into());
    }
    Ok(())
}

#[cli_test]
fn anchors_filters_at_the_transferred_name_and_preserves_receiver_layout(
    cx: &TestContext,
) -> Result {
    let dir = cx.workspace()?;
    let root = dir.path();
    fs::create_dir_all(root.join("outer/src/deep"))?;
    for name in ["top", "deep/top"] {
        fs::write(root.join("outer/src").join(name), name)?;
    }
    for (source, dest, prefix) in [
        ("outer/src", "named", "named/src"),
        ("outer/src/", "slash", "slash"),
        ("outer/src/.", "dot", "dot"),
    ] {
        dir.cmd()
            .args([
                "-r",
                "--exclude",
                "/src/top",
                "--exclude",
                "deep/top",
                source,
                dest,
            ])
            .assert()
            .code(0)
            .stdout("")
            .stderr("");
        let base = root.join(prefix);
        if !base.join("deep").is_dir()
            || base.join("deep/top").exists()
            || base.join("top").exists() != (dest != "named")
        {
            return Err("source spelling selected the wrong names or receiver layout".into());
        }
    }
    dir.cmd()
        .args([
            "-r",
            "--exclude",
            "top",
            "--exclude",
            "deep/",
            "outer/src",
            "empty",
        ])
        .assert()
        .code(0);
    dir.cmd()
        .args(["outer/src/top", "receiver/"])
        .assert()
        .code(0);
    if fs::read(root.join("receiver/top"))? != b"top" {
        return Err("a destination ending in a slash should contain the source name".into());
    }
    dir.cmd()
        .args(["-rn", "outer/src", "preview"])
        .assert()
        .code(0);
    if root.join("preview").exists() {
        return Err("a dry run created the missing receiver".into());
    }
    if fs::read_dir(root.join("empty"))?.next().is_some() {
        return Err(
            "a directory with all its children excluded should be renamed to the receiver".into(),
        );
    }
    Ok(())
}
