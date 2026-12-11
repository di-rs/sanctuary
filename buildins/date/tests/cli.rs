use cli_testing::{TestContext, cli_test};
use std::{
    fs::File,
    time::{Duration, UNIX_EPOCH},
};

cli_testing::readme_example!(0, "1970-01-01T00:00:00Z\n");

#[cli_test]
fn file_modification_time(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let work = cx.workspace()?;
    File::create(work.path().join("record"))?.set_modified(
        UNIX_EPOCH
            .checked_add(Duration::from_secs(123))
            .ok_or("timestamp exceeds platform range")?,
    )?;
    work.cmd()
        .args(["-u", "-r", "record", "+%s"])
        .assert()
        .code(0)
        .stdout("123\n")
        .stderr("");
    Ok(())
}

#[cli_test]
fn invalid_date_is_reported(cx: &TestContext) {
    cx.cmd()
        .args(["-u", "-d", "2024-02-30"])
        .assert()
        .code(1)
        .stdout("")
        .stderr("date: invalid date: 2024-02-30\n");
}

#[cli_test]
fn local_zone_labels(cx: &TestContext) {
    for (zone, expected) in [
        (":UTC", "UTC +00:00\n"),
        ("Etc/UCT", "UTC +00:00\n"),
        ("Asia/Kolkata", "+05:30 +05:30\n"),
        ("Europe/London", "+00:00 +00:00\n"),
    ] {
        cx.cmd()
            .env("TZ", zone)
            .args(["-d", "@1704067200", "+%Z %:z"])
            .assert()
            .code(0)
            .stdout(expected)
            .stderr("");
    }
}
