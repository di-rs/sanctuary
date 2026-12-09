use cli_testing::{TestContext, cli_test};
use std::{fs, os::unix::fs::symlink};

type Result = std::result::Result<(), Box<dyn std::error::Error>>;

cli_testing::readme_example!(0, "/\n");

#[cli_test]
fn resolves_intermediate_and_dangling_links_in_order(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    fs::create_dir_all(dir.path().join("tree/sub"))?;
    symlink("tree/sub", dir.path().join("alias"))?;
    symlink("leaf", dir.path().join("tree/dangling"))?;
    let expected = fs::canonicalize(dir.path())?.join("tree/leaf");
    let mut bytes = expected.as_os_str().as_encoded_bytes().to_vec();
    bytes.push(b'\n');
    dir.cmd()
        .arg("alias/../dangling")
        .assert()
        .code(0)
        .stdout(bytes)
        .stderr("");
    dir.cmd()
        .args(["-eq", "alias/../dangling"])
        .assert()
        .code(1)
        .stdout("")
        .stderr("");
    Ok(())
}

#[cli_test]
fn rejects_missing_parents_and_loops(cx: &TestContext) -> Result {
    let dir = cx.workspace()?;
    symlink("cycle", dir.path().join("cycle"))?;
    fs::write(dir.path().join("file"), b"")?;
    for p in [
        "missing/child",
        "missing/.",
        "missing/../file",
        "cycle",
        "",
        "file/",
        "file/.",
    ] {
        dir.cmd()
            .args(["-q", p])
            .assert()
            .code(1)
            .stdout("")
            .stderr("");
    }
    Ok(())
}
