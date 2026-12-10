cli_testing::readme_example!(0, "1 build passed\n2 test failed\n");

use cli_testing::{TestContext, cli_test};
use std::fs;

#[cli_test]
fn trailing_blank_separators_do_not_create_output_fields(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("right"), b"a y\n")?;
    for args in [vec!["-", "right"], vec!["-e", "X", "-", "right"]] {
        dir.cmd()
            .args(args)
            .write_stdin("  a x \t\n")
            .assert()
            .success()
            .stdout("a x y\n")
            .stderr("");
    }
    Ok(())
}
