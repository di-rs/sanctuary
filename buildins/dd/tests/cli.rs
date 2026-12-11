use cli_testing::{TestContext, cli_test};
use std::fs;

cli_testing::readme_example!(0, "cdef");

#[cli_test]
fn seek_overwrites_only_the_requested_region(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let target = dir.path().join("target");
    fs::write(&target, b"abcdefgh")?;
    dir.cmd()
        .args(["of=target", "bs=2", "seek=1", "conv=notrunc", "status=none"])
        .write_stdin("XY")
        .assert()
        .success()
        .stdout("")
        .stderr("");
    if fs::read(&target)? != b"abXYefgh" {
        return Err("unexpected file contents".into());
    }
    dir.cmd()
        .args(["of=target", "bs=2", "seek=2", "count=0", "status=none"])
        .assert()
        .success();
    if fs::read(&target)? != b"abXY" {
        return Err("unexpected file contents".into());
    }
    dir.cmd()
        .args(["if=target", "of=target", "status=none"])
        .assert()
        .code(1);
    if fs::read(&target)? != b"abXY" {
        return Err("unexpected file contents".into());
    }
    Ok(())
}

#[cli_test]
fn seeks_forward_from_the_inherited_output_position(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    use std::io::{Seek, SeekFrom, Write};
    let dir = cx.workspace()?;
    let input = dir.path().join("input");
    let target = dir.path().join("output");
    fs::write(&input, b"X")?;
    for (initial, position, count, expected, final_position) in [
        (b"".as_slice(), 0, "count=1", b"\0X".as_slice(), 2),
        (b"prefix", 6, "count=1", b"prefix\0X", 8),
        (b"012345", 2, "count=1", b"012X45", 4),
        (b"012345", 2, "count=0", b"012345", 3),
    ] {
        let mut output = fs::File::create(&target)?;
        output.write_all(initial)?;
        output.seek(SeekFrom::Start(position))?;
        let result = dir
            .std_command()
            .args(["bs=1", "seek=1", count, "conv=notrunc", "status=none"])
            .stdin(fs::File::open(&input)?)
            .stdout(output.try_clone()?)
            .output()?;
        if !result.status.success()
            || !result.stderr.is_empty()
            || fs::read(&target)? != expected
            || output.stream_position()? != final_position
        {
            return Err(format!("incorrect inherited output after seeking from {position}").into());
        }
    }
    Ok(())
}
