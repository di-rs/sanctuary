use cli_testing::{TestContext, cli_test};
cli_testing::readme_example!(0, "pid 4026531836\n");

#[cli_test]
fn distinguishes_missing_uid_from_root(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let pid = dir.path().join("proc/42");
    std::fs::create_dir_all(pid.join("ns"))?;
    std::fs::write(pid.join("stat"), "42 (worker) S 1 1\n")?;
    std::os::unix::fs::symlink("pid:[42]", pid.join("ns/pid"))?;
    for expected in ["- -\n", "0 0\n"] {
        dir.cmd()
            .env("SANCTUARY_SYSROOT", dir.path())
            .args(["-rn", "-o", "UID,USER"])
            .assert()
            .code(0)
            .stdout(expected)
            .stderr("");
        std::fs::write(pid.join("status"), "Uid:\t0 0 0 0\n")?;
    }
    Ok(())
}
