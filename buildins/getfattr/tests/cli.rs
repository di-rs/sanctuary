cli_testing::readme_example!(0, "");

use cli_testing::{TestContext, cli_test};
use std::{fs, os::unix::fs::symlink};

#[cli_test]
fn prints_sorted_names_encoded_values_and_raw_link_target(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let w = cx.workspace()?;
    let p = w.path().join("sample");
    fs::write(&p, b"")?;
    xattr::set(&p, "user.z", b"\0\xff")?;
    xattr::set(&p, "user.a", b"say \"yes\"")?;
    symlink("sample", w.path().join("link"))?;
    w.cmd()
        .args(["-d", "sample"])
        .assert()
        .success()
        .stdout("# file: sample\nuser.a=\"say \\\"yes\\\"\"\nuser.z=0sAP8=\n\n")
        .stderr("");
    w.cmd()
        .args(["-e", "hex", "-n", "user.z", "sample"])
        .assert()
        .success()
        .stdout("# file: sample\nuser.z=0x00ff\n\n");
    w.cmd()
        .args(["--only-values", "-n", "user.z", "link"])
        .assert()
        .success()
        .stdout(vec![0, 255]);
    w.cmd()
        .args(["-h", "-n", "user.z", "link"])
        .assert()
        .failure();
    w.cmd()
        .args(["-m", "^user\\.a$", "sample"])
        .assert()
        .success()
        .stdout("# file: sample\nuser.a\n\n");
    Ok(())
}

#[cli_test]
fn long_help_prints_usage(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let w = cx.workspace()?;
    let output = w.cmd().arg("--help").assert().success().stderr("");
    if !output
        .get_output()
        .stdout
        .windows(6)
        .any(|window| window == b"Usage:")
    {
        return Err("missing usage in help".into());
    }
    Ok(())
}
