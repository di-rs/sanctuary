cli_testing::readme_example!(0, "          124 forks\n");

#[cli_testing::cli_test]
fn first_row_rates_match_bookworm_on_multicore_input(
    cx: &cli_testing::TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let proc = dir.path().join("root/proc");
    std::fs::create_dir_all(&proc)?;
    std::fs::write(proc.join("vmstat"), "")?;
    std::fs::write(proc.join("meminfo"), "")?;
    std::fs::write(proc.join("uptime"), "10.00 30.00\n")?;
    std::fs::write(
        proc.join("stat"),
        "cpu  1000 0 0 3000 0 0 0 0 0 0\n\
         cpu0 250 0 0 750 0 0 0 0 0 0\n\
         cpu1 250 0 0 750 0 0 0 0 0 0\n\
         cpu2 250 0 0 750 0 0 0 0 0 0\n\
         cpu3 250 0 0 750 0 0 0 0 0 0\nintr 1000\nctxt 2000\n",
    )?;
    // Debian procps-ng 4.0.2 on this four-core snapshot, with 100 ticks per second.
    let output = dir
        .cmd()
        .env("SANCTUARY_SYSROOT", dir.path().join("root"))
        .output()?;
    let text = std::str::from_utf8(&output.stdout)?;
    let fields = text
        .lines()
        .last()
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>();
    if !output.status.success() || fields.get(10..15) != Some(&["25", "50", "25", "0", "75"]) {
        return Err(format!("unexpected multicore rates or CPU percentages: {text}").into());
    }
    Ok(())
}
