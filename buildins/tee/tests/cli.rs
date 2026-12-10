use cli_testing::{TestContext, cli_test};
use std::fs;

cli_testing::readme_example!(0, "test result\n");

#[cli_test]
fn writes_and_appends_every_output(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("first"), "old contents")?;
    dir.cmd()
        .args(["first", "second"])
        .write_stdin("new\n")
        .assert()
        .code(0)
        .stdout("new\n")
        .stderr("");
    dir.cmd()
        .args(["-a", "first", "second"])
        .write_stdin("more")
        .assert()
        .code(0)
        .stdout("more")
        .stderr("");
    for file in ["first", "second"] {
        if fs::read(dir.path().join(file))? != b"new\nmore" {
            return Err("file did not receive both writes".into());
        }
    }
    Ok(())
}

#[cli_test]
fn continues_after_one_destination_fails(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let result = dir
        .cmd()
        .args(["missing/entry", "valid"])
        .write_stdin("data")
        .output()?;
    if result.status.code() != Some(1)
        || result.stdout != b"data"
        || !String::from_utf8_lossy(&result.stderr).contains("missing/entry")
        || fs::read(dir.path().join("valid"))? != b"data"
    {
        return Err("valid destinations must still receive the input".into());
    }
    Ok(())
}

#[cfg(unix)]
#[cli_test]
fn pipe_mode_continues_after_stdout_closes(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    use std::{io, time::Duration};
    use wait_timeout::ChildExt as _;

    let dir = cx.workspace()?;
    let data = vec![0x81; 256 * 1024];
    let input = dir.path().join("input");
    let errors = dir.path().join("errors");
    fs::write(&input, &data)?;
    let (reader, writer) = io::pipe()?;
    drop(reader);
    let mut child = dir
        .std_command()
        .args(["-p", "copy"])
        .stdin(fs::File::open(input)?)
        .stdout(writer)
        .stderr(fs::File::create(&errors)?)
        .spawn()?;
    let status = match child.wait_timeout(Duration::from_secs(10)) {
        Ok(Some(status)) => status,
        result => {
            let _ = child.kill();
            child.wait()?;
            result?;
            return Err("tee did not exit after its output pipe closed".into());
        }
    };
    if status.code() != Some(0)
        || !fs::read(errors)?.is_empty()
        || fs::read(dir.path().join("copy"))? != data
    {
        return Err("a closed pipe interrupted the file copy".into());
    }
    Ok(())
}
