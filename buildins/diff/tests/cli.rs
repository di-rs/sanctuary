cli_testing::readme_example!(1, "--- original\n+++ updated\n@@ -1 +1 @@\n-build\n+test\n");

use cli_testing::{TestContext, cli_test};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};

#[cli_test]
fn unified_output_applies_to_the_original_bytes(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let original = b"alpha\nrepeat\nkeep\nrepeat\nold\n";
    let updated = b"repeat\ninsert\nkeep\nrepeat\nnew\ntail";
    fs::write(dir.path().join("original"), original)?;
    fs::write(dir.path().join("updated"), updated)?;
    let result = dir
        .cmd()
        .args([
            "-u", "-L", "original", "-L", "original", "original", "updated",
        ])
        .output()?;
    let mut patch = Command::new("/usr/bin/patch")
        .current_dir(dir.path())
        .arg("-p0")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()?;
    patch
        .stdin
        .take()
        .ok_or("missing patch input")?
        .write_all(&result.stdout)?;
    if result.status.code() != Some(1)
        || !patch.wait()?.success()
        || fs::read(dir.path().join("original"))? != updated
    {
        return Err("system patch did not reconstruct the updated bytes".into());
    }
    Ok(())
}
