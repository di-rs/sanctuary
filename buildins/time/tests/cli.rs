use cli_testing::{TestContext, cli_test};
use std::fs;

cli_testing::readme_example!(0, "ready");

#[cli_test]
fn portable_measurement_contains_actual_child_elapsed_time(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    dir.cmd()
        .args([
            "-p",
            "-o",
            "report",
            "/bin/sh",
            "-c",
            "sleep 0.08; printf job",
        ])
        .assert()
        .success()
        .stdout("job")
        .stderr("");
    let text = fs::read_to_string(dir.path().join("report"))?;
    let mut rows = text.lines();
    for (index, label) in ["real", "user", "sys"].into_iter().enumerate() {
        let (key, value) = rows
            .next()
            .and_then(|r| r.split_once(' '))
            .ok_or("incomplete timing report")?;
        let seconds = value.parse::<f64>()?;
        if key != label || !seconds.is_finite() || seconds < 0.0 || index == 0 && seconds < 0.07 {
            return Err("incorrect resource measurement".into());
        }
    }
    if rows.next().is_some() {
        return Err("extra timing lines".into());
    }
    Ok(())
}

#[cli_test]
fn appends_custom_statuses_and_distinguishes_execution_failure(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let report = dir.path().join("report");
    fs::write(&report, "previous\n")?;
    dir.cmd()
        .args([
            "-q", "-a", "-o", "report", "-f", "%x", "/bin/sh", "-c", "exit 7",
        ])
        .assert()
        .code(7);
    if fs::read_to_string(report)? != "previous\n7\n" {
        return Err("append overwrote the previous report".into());
    }
    dir.cmd()
        .args(["-o", "/dev/null", "missing-sanctuary-timed-program"])
        .assert()
        .code(127);
    Ok(())
}

#[cli_test]
fn verbose_report_measures_peak_memory_and_page_size(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    dir.cmd()
        .args(["-v", "-o", "report", "/bin/sh", "-c", "printf ready"])
        .assert()
        .success()
        .stdout("ready");
    let report = fs::read_to_string(dir.path().join("report"))?;
    for key in [
        "Maximum resident set size (kbytes): ",
        "Page size (bytes): ",
    ] {
        let value = report
            .lines()
            .find_map(|s| s.trim_start().strip_prefix(key))
            .ok_or("missing memory statistic")?
            .parse::<u64>()?;
        if value == 0 {
            return Err("empty memory statistic".into());
        }
    }
    Ok(())
}
