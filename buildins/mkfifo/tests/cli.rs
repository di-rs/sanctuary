cli_testing::readme_example!(0, "");

use cli_testing::{TestContext, cli_test};
use std::{
    fs,
    os::unix::fs::{FileTypeExt, PermissionsExt},
};

#[cli_test]
fn exact_fifo_mode_and_an_existing_file_are_preserved(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    fs::write(dir.path().join("occupied"), "preserve")?;
    dir.cmd()
        .args(["-m", "u=rw,g=r,o=", "occupied", "channel"])
        .assert()
        .failure();
    let meta = fs::metadata(dir.path().join("channel"))?;
    if !meta.file_type().is_fifo()
        || meta.permissions().mode() & 0o777 != 0o640
        || fs::read(dir.path().join("occupied"))? != b"preserve"
    {
        return Err("incorrect FIFO type, mode, or replacement of existing file".into());
    }
    Ok(())
}
