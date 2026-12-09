use cli_testing::{TestContext, cli_test};
use std::{fs, process::Stdio};

cli_testing::readme_example!(0, "ready\n");

#[cli_test]
fn input_can_be_the_destination_even_when_it_spills_to_disk(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let path = dir.path().join("large");
    let data = vec![0x83; 2 * 1024 * 1024];
    fs::write(&path, &data)?;
    let output = dir
        .std_command()
        .arg(&path)
        .stdin(Stdio::from(fs::File::open(&path)?))
        .output()?;
    if output.status.code() != Some(0)
        || !output.stdout.is_empty()
        || !output.stderr.is_empty()
        || fs::read(&path)? != data
    {
        return Err("sponge changed the input while still reading it".into());
    }
    Ok(())
}

#[cfg(unix)]
#[cli_test]
fn appends_through_a_symlink(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let path = dir.path().join("target");
    let link = dir.path().join("alias");
    fs::write(&path, b"before")?;
    std::os::unix::fs::symlink(&path, &link)?;
    dir.cmd()
        .args(["-a", "alias"])
        .write_stdin("after")
        .assert()
        .code(0)
        .stderr("")
        .stdout("");
    if !link.is_symlink() || fs::read(path)? != b"beforeafter" {
        return Err("append did not preserve the link and target".into());
    }
    Ok(())
}
