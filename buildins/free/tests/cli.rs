cli_testing::readme_example!(
    0,
    "               total        used        free      shared  buff/cache   available\nMem:               4           2           1           0           0           2\nSwap:              0           0           0\n"
);

#[cli_testing::cli_test]
fn rejects_missing_memory_totals(
    cx: &cli_testing::TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let d = cx.workspace()?;
    std::fs::create_dir(d.path().join("proc"))?;
    std::fs::write(d.path().join("proc/meminfo"), b"MemFree: 12 kB\n")?;
    d.cmd().arg("--help").assert().success();
    d.cmd()
        .env("SANCTUARY_SYSROOT", d.path())
        .assert()
        .code(1)
        .stdout("");
    Ok(())
}
