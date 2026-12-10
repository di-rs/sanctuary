cli_testing::readme_example!(0, "");

use cli_testing::{TestContext, cli_test};
use std::fs;

#[cli_test]
fn fixed_bytes_preserve_every_byte_and_use_the_requested_names(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    dir.cmd()
        .args(["-d", "-a1", "-b2", "--additional-suffix=.bin", "-", "part"])
        .write_stdin([0, 255, 10, 2, 7].to_vec())
        .assert()
        .success()
        .stdout("");
    let path = dir.path();
    if fs::read(path.join("part0.bin"))? != [0, 255]
        || fs::read(path.join("part1.bin"))? != [10, 2]
        || fs::read(path.join("part2.bin"))? != [7]
        || path.join("part3.bin").exists()
    {
        return Err("unexpected byte chunks".into());
    }
    Ok(())
}

#[cli_test]
fn empty_input_creates_nothing_and_an_input_alias_is_preserved(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    dir.cmd()
        .args(["-l", "1"])
        .write_stdin("")
        .assert()
        .success();
    if dir.path().join("xaa").exists() {
        return Err("created a spurious output".into());
    }
    fs::write(dir.path().join("xaa"), b"a\nb\n")?;
    dir.cmd().args(["-l", "1", "xaa"]).assert().failure();
    if fs::read(dir.path().join("xaa"))? != b"a\nb\n" {
        return Err("input was truncated".into());
    }
    Ok(())
}

#[cli_test]
fn consecutive_records_keep_unterminated_input_and_empty_lines(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    dir.cmd()
        .args(["-l2", "-", "lines"])
        .write_stdin("one\n\nthree")
        .assert()
        .success();
    if fs::read(dir.path().join("linesaa"))? != b"one\n\n"
        || fs::read(dir.path().join("linesab"))? != b"three"
    {
        return Err("line boundary changed".into());
    }
    Ok(())
}

#[cli_test]
fn splits_long_lines_across_input_buffers(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let mut first = vec![b'x'; 256 * 1024];
    first.push(b'\n');
    let mut input = first.clone();
    input.extend_from_slice(b"last");
    dir.cmd()
        .args(["-l1", "-", "part"])
        .write_stdin(input)
        .assert()
        .code(0)
        .stdout("")
        .stderr("");
    if fs::read(dir.path().join("partaa"))? != first
        || fs::read(dir.path().join("partab"))? != b"last"
        || dir.path().join("partac").exists()
    {
        return Err("multi-buffer line was split or final record changed".into());
    }
    Ok(())
}

#[cli_test]
fn writes_a_long_line_before_stdin_reaches_eof(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    use std::{
        io::Write,
        thread,
        time::{Duration, Instant},
    };
    let dir = cx.workspace()?;
    let (reader, mut writer) = std::io::pipe()?;
    let mut child = dir
        .std_command()
        .args(["-l1", "-", "part"])
        .stdin(reader)
        .spawn()?;
    let feeder = thread::spawn(move || {
        let data = vec![b'x'; 64 * 1024];
        let written = writer.write_all(&data);
        (writer, written, data)
    });
    let started = Instant::now();
    let output = dir.path().join("partaa");
    let visible = loop {
        if fs::metadata(&output).is_ok_and(|m| m.len() > 0) {
            break true;
        }
        if started.elapsed() > Duration::from_secs(5) {
            break false;
        }
        thread::sleep(Duration::from_millis(10));
    };
    if !visible {
        let _ = child.kill();
    }
    let (writer, written, data) = feeder.join().map_err(|_| "stdin feeder panicked")?;
    drop(writer);
    let status = child.wait()?;
    if !visible {
        return Err("split buffered a long record until EOF".into());
    }
    written?;
    if !status.success() || fs::read(output)? != data {
        return Err("streamed output lost bytes".into());
    }
    Ok(())
}
