use cli_testing::{TestContext, cli_test};
use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

cli_testing::readme_example!(0, "MODE=test\n");

#[cli_test]
fn prints_modified_environment_as_bytes(cx: &TestContext) {
    cx.cmd()
        .env_clear()
        .env("REMOVE", "before")
        .env("KEEP", "after")
        .args(["-0", "-u", "REMOVE", "-u", "__LLVM_PROFILE_RT_INIT_ONCE"])
        .args(["EXTRA=first", "EXTRA=last", "EMPTY="])
        .arg(OsStr::from_bytes(b"RAW=\xff"))
        .assert()
        .success()
        .stdout(b"KEEP=after\0EXTRA=last\0EMPTY=\0RAW=\xff\0".as_slice())
        .stderr("");
    cx.cmd()
        .env("BEFORE", "yes")
        .args(["-", "AFTER=a=b"])
        .assert()
        .success()
        .stdout("AFTER='a=b'\n")
        .stderr("");
}

#[cli_test]
fn executes_child_with_its_arguments_and_status(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    cx.cmd()
        .arg("-i")
        .arg("-C")
        .arg(dir.path())
        .args(["A=x", "/bin/sh", "-c", "test \"$A\" = x && pwd && exit 41"])
        .assert()
        .code(41)
        .stdout(format!("{}\n", dir.path().canonicalize()?.display()))
        .stderr("");
    cx.cmd().arg(dir.path()).assert().code(126).stdout("");
    cx.cmd()
        .arg("sanctuary-missing-program-5316")
        .assert()
        .code(127)
        .stdout("");
    cx.cmd()
        .arg("-C")
        .arg(dir.path().join("missing"))
        .arg("/bin/sh")
        .assert()
        .code(125)
        .stdout("");
    cx.cmd()
        .args(["-0", "/bin/sh"])
        .assert()
        .code(125)
        .stdout("");
    Ok(())
}
