use cli_testing::{TestContext, cli_test};
use nix::fcntl::{Flock, FlockArg};
use std::{
    fs::File,
    process::Command,
    time::{Duration, Instant},
};

cli_testing::readme_example!(0, "ready");

#[cli_test]
fn shared_readers_coexist_but_writers_time_out(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let file = File::create(dir.path().join("guard"))?;
    let lock = Flock::lock(file, FlockArg::LockShared).map_err(|(_, e)| e)?;
    dir.cmd()
        .args(["-s", "-n", "guard", "/usr/bin/true"])
        .assert()
        .success();
    let start = Instant::now();
    dir.cmd()
        .args(["-E", "49", "-w", "0.025", "guard", "/usr/bin/true"])
        .assert()
        .code(49);
    if start.elapsed() < Duration::from_millis(20) {
        return Err("contention timeout returned too early".into());
    }
    drop(lock);
    dir.cmd()
        .args(["-n", "guard", "/usr/bin/true"])
        .assert()
        .success();
    Ok(())
}

#[cli_test]
fn inherited_shell_descriptor_stays_locked_until_explicit_unlock(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let command = dir.std_command();
    let result = Command::new("/bin/sh")
        .current_dir(dir.path())
        .args([
            "-c",
            r#"
        exec 9>guard
        "$1" -n 9 || exit 10
        "$1" -n -E 47 guard /usr/bin/true
        test "$?" = 47 || exit 11
        "$1" -u 9 || exit 12
        "$1" -F -n guard /usr/bin/true
    "#,
            "sh",
        ])
        .arg(command.get_program())
        .status()?;
    if !result.success() {
        return Err("inherited file-description lock was lost or leaked".into());
    }
    Ok(())
}
