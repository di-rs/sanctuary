cli_testing::readme_example!(0, "up 2 hours, 1 minute\n");

#[cli_testing::cli_test]
fn snapshot_boot_time_and_invalid_uptime(
    cx: &cli_testing::TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let d = cx.workspace()?;
    std::fs::create_dir(d.path().join("proc"))?;
    std::fs::write(d.path().join("proc/stat"), b"btime 1000000\n")?;
    d.cmd()
        .env("SANCTUARY_SYSROOT", d.path())
        .env("TZ", "UTC")
        .arg("-s")
        .assert()
        .success()
        .stdout("1970-01-12 13:46:40\n");
    std::fs::write(d.path().join("proc/uptime"), b"broken 2.0\n")?;
    d.cmd()
        .env("SANCTUARY_SYSROOT", d.path())
        .arg("-p")
        .assert()
        .code(1);
    Ok(())
}
