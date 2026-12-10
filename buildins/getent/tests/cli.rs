use cli_testing::{TestContext, cli_test};
use std::process::Command;

cli_testing::readme_example!(0, "tcp                   6 TCP\n");

#[cli_test]
fn verifies_an_account_by_both_name_and_numeric_id(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let lookup = r"import os, pwd, sys
key = sys.argv[1]
record = pwd.getpwuid(int(key)) if key.isdecimal() else pwd.getpwnam(key)
sys.stdout.buffer.write(os.fsencode(':'.join(map(str, record)) + '\n'))";
    for key in ["root", "0"] {
        let reference = Command::new("/usr/bin/python3")
            .args(["-c", lookup, key])
            .output()?;
        if !reference.status.success() {
            return Err(format!("native passwd lookup failed for {key}").into());
        }
        let result = cx.cmd().args(["passwd", key]).assert().code(0).stderr("");
        if result.get_output().stdout != reference.stdout {
            return Err(format!("passwd record for {key} differs from the native lookup").into());
        }
    }
    Ok(())
}
