cli_testing::readme_example!(0, "");
use cli_testing::{TestContext, cli_test};
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
};
#[cli_test]
fn changes_only_requested_entries(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let w = cx.workspace()?;
    let path = w.path().join("sample");
    fs::write(&path, b"")?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o751))?;
    w.cmd()
        .args(["-m", "g::r--,o::---", "sample"])
        .assert()
        .success();
    if fs::metadata(&path)?.mode() & 0o777 != 0o740 {
        return Err("unexpected file mode".into());
    }
    w.cmd()
        .args(["-m", "u::0,o::invalid", "sample"])
        .assert()
        .failure();
    if fs::metadata(&path)?.mode() & 0o777 != 0o740 {
        return Err("unexpected file mode".into());
    }
    Ok(())
}

#[cfg(target_os = "linux")]
#[cli_test]
fn named_permissions_require_filesystem_acl_support(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let w = cx.workspace()?;
    let path = w.path().join("sample");
    fs::write(&path, b"")?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o751))?;
    let minimal = [
        2, 0, 0, 0, 1, 0, 7, 0, 255, 255, 255, 255, 4, 0, 5, 0, 255, 255, 255, 255, 32, 0, 1, 0,
        255, 255, 255, 255,
    ];
    let result = xattr::set_deref(&path, "system.posix_acl_access", &minimal);
    let mut cmd = w.cmd();
    cmd.args(["-m", "g::rw,u:42:rwx", "sample"]);
    match result {
        Ok(()) => {
            cmd.assert().success();
            // Linux's version-2 xattr ABI, independently specified here in canonical order.
            let expected = [
                (1u16, 7u16, u32::MAX),
                (2, 7, 42),
                (4, 6, u32::MAX),
                (16, 7, u32::MAX),
                (32, 1, u32::MAX),
            ];
            let mut raw = 2u32.to_le_bytes().to_vec();
            for (tag, bits, id) in expected {
                raw.extend(tag.to_le_bytes());
                raw.extend(bits.to_le_bytes());
                raw.extend(id.to_le_bytes());
            }
            if xattr::get_deref(&path, "system.posix_acl_access")?.as_deref() != Some(&raw)
                || fs::metadata(&path)?.mode() & 0o777 != 0o771
            {
                return Err(
                    "named ACL or effective mode differs from the requested entries".into(),
                );
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::Unsupported => {
            cmd.assert().code(1);
            if fs::metadata(&path)?.mode() & 0o777 != 0o751 {
                return Err("failed change altered permissions".into());
            }
        }
        Err(e) => return Err(e.into()),
    }
    Ok(())
}
