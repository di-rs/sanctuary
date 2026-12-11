use cli_testing::{TestContext, cli_test};
use std::{
    fs,
    os::unix::fs::{MetadataExt, symlink},
};

type Result = std::result::Result<(), Box<dyn std::error::Error>>;

#[cli_test]
fn readme_example(cx: &TestContext) -> Result {
    let d = cx.workspace()?;
    d.cmd().arg("--help").assert().success().stderr("");
    d.readme_cmd()?.assert().success().stdout("").stderr("");
    if fs::metadata(d.path().join("artifact"))?.uid()
        != fs::metadata(d.path().join("reference"))?.uid()
    {
        return Err("ownership differs".into());
    }
    Ok(())
}

#[cli_test]
fn recursive_dangling_links_and_multiple_operands(cx: &TestContext) -> Result {
    let d = cx.workspace()?;
    fs::create_dir(d.path().join("dir"))?;
    fs::write(d.path().join("dir/file"), b"unchanged")?;
    symlink("missing", d.path().join("dir/link"))?;
    let spec = fs::metadata(d.path().join("dir"))?.uid().to_string();
    d.cmd()
        .args(["-R", &spec, "dir"])
        .assert()
        .success()
        .stderr("");
    d.cmd().args(["-h", &spec, "dir/link"]).assert().success();
    d.cmd().args([&spec, "dir/link"]).assert().code(1);
    d.cmd()
        .args(["-f", &spec, "absent", "dir/file"])
        .assert()
        .code(1)
        .stderr("");
    if fs::read(d.path().join("dir/file"))? != b"unchanged"
        || !d.path().join("dir/link").is_symlink()
    {
        return Err("unexpected entry replacement".into());
    }
    Ok(())
}

#[cli_test]
fn changes_the_group_without_following_a_directory_link(cx: &TestContext) -> Result {
    let d = cx.workspace()?;
    let directory = d.path().join("directory");
    let leaf = directory.join("leaf");
    let outside = d.path().join("outside");
    fs::create_dir(&directory)?;
    fs::write(&leaf, b"file")?;
    fs::write(&outside, b"outside")?;
    symlink(&outside, directory.join("link"))?;
    let original = fs::metadata(&outside)?.gid();
    let Some(alternate) = rustix::process::getgroups()?
        .into_iter()
        .map(rustix::process::Gid::as_raw)
        .find(|gid| *gid != original)
    else {
        return Ok(());
    };
    let group = format!(":{alternate}");
    d.cmd()
        .args(["-R", &group, "directory"])
        .assert()
        .success()
        .stderr("");
    if fs::metadata(&leaf)?.gid() != alternate
        || fs::metadata(&directory)?.gid() != alternate
        || fs::symlink_metadata(directory.join("link"))?.gid() != alternate
        || fs::metadata(&outside)?.gid() != original
    {
        return Err("recursive ownership crossed the symlink or missed an entry".into());
    }
    Ok(())
}
