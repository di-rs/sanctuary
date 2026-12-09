use cli_testing::{TestContext, cli_test};

cli_testing::readme_example!(0, "ready\nready\nready\n");

#[cfg(unix)]
#[cli_test]
fn raw_lines_and_closed_reader(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    use std::{
        ffi::OsStr,
        io::Read,
        os::{
            fd::OwnedFd,
            unix::{ffi::OsStrExt, net::UnixStream, process::ExitStatusExt},
        },
        process::Stdio,
        time::Duration,
    };
    use wait_timeout::ChildExt;
    let raw = OsStr::from_bytes(b"\xff");
    for (words, expected) in [
        (Vec::new(), &b"y\ny\ny\n"[..]),
        (
            vec![OsStr::new("one"), OsStr::new("two")],
            b"one two\none two\n",
        ),
        (vec![OsStr::new("")], b"\n\n\n"),
        (
            vec![OsStr::new("--"), OsStr::new("-a"), raw],
            b"-a \xff\n-a \xff\n",
        ),
    ] {
        let (mut reader, writer) = UnixStream::pair()?;
        let limit = Duration::from_secs(5);
        reader.set_read_timeout(Some(limit))?;
        let mut child = cx
            .std_command()
            .args(words)
            .stdout(Stdio::from(OwnedFd::from(writer)))
            .stderr(Stdio::piped())
            .spawn()?;
        let mut bytes = vec![0; expected.len()];
        let read = reader.read_exact(&mut bytes);
        drop(reader);
        if child.wait_timeout(limit)?.is_none() {
            child.kill()?;
            child.wait()?;
            return Err("writer failed to stop after the reader closed".into());
        }
        let output = child.wait_with_output()?;
        read?;
        if bytes != expected
            || output.status.signal() != Some(signal_hook::consts::SIGPIPE)
            || !output.stderr.is_empty()
        {
            return Err(
                format!("unexpected sequence or writer status: {bytes:?}, {output:?}").into(),
            );
        }
    }
    Ok(())
}
