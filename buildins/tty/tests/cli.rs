use assert_cmd::assert::OutputAssertExt;
use cli_testing::{TestContext, cli_test};
use nix::pty::openpty;
use std::{fs::File, io, process::Command};

cli_testing::readme_example!(1, "not a tty\n");

#[cli_test]
fn terminal_device_matches_system_tty(cx: &TestContext) -> io::Result<()> {
    let pair = openpty(None, None)?;
    let slave = File::from(pair.slave);
    let reference = Command::new("/usr/bin/tty")
        .stdin(slave.try_clone()?)
        .output()?
        .assert()
        .code(0);
    for args in [&[][..], &["--silent"][..]] {
        let expected = if args.is_empty() {
            reference.get_output().stdout.clone()
        } else {
            Vec::new()
        };
        cx.std_command()
            .args(args)
            .stdin(slave.try_clone()?)
            .output()?
            .assert()
            .code(0)
            .stderr("")
            .stdout(expected);
    }
    Ok(())
}
