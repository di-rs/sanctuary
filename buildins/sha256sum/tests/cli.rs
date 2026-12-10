cli_testing::readme_example!(
    0,
    "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  -\n"
);

use cli_testing::{TestContext, cli_test};

#[cli_test]
fn checks_escaped_names_without_reopening_manifest_stdin(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    std::fs::write(dir.path().join("line\nbreak"), b"abc")?;
    let record =
        "\\ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  line\\nbreak\n";
    dir.cmd()
        .arg("line\nbreak")
        .assert()
        .code(0)
        .stdout(record)
        .stderr("");
    dir.cmd()
        .args(["-c", "--status", "-"])
        .write_stdin(record)
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    Ok(())
}

#[cli_test]
fn continues_after_missing_input(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    std::fs::write(dir.path().join("exists"), b"abc")?;
    let output = dir.cmd().args(["missing", "exists"]).output()?;
    if output.status.code() != Some(1)
        || output.stdout
            != b"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  exists\n"
        || !String::from_utf8_lossy(&output.stderr).contains("missing")
    {
        return Err("read errors must report the affected path and preserve later records".into());
    }
    Ok(())
}

#[cli_test]
fn rejects_stdin_referring_to_itself(cx: &TestContext) {
    let manifest = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  -\n";
    cx.cmd()
        .args(["-c", "-"])
        .write_stdin(manifest)
        .assert()
        .code(1)
        .stdout("")
        .stderr("-: no file was verified\n");
}

#[cfg(unix)]
#[cli_test]
fn stops_before_later_operands_when_stdout_closes(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    std::fs::write(dir.path().join("input"), b"abc")?;
    let (reader, writer) = std::io::pipe()?;
    drop(reader);
    let output = dir
        .std_command()
        .args(std::iter::repeat_n("input", 256))
        .arg("must-not-be-opened")
        .stdout(writer)
        .output()?;
    let diagnostic = String::from_utf8_lossy(&output.stderr);
    if output.status.code() != Some(1)
        || diagnostic.is_empty()
        || diagnostic.contains("must-not-be-opened")
    {
        return Err(format!("output error did not stop input processing: {diagnostic}").into());
    }
    Ok(())
}
