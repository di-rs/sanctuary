use cli_testing::{TestContext, cli_test};

#[cli_test]
fn runs(cx: &TestContext) {
    let mut cmd = cx.cmd();
    cmd.arg("Hello")
        .assert()
        .success()
        .stdout("Hello\n")
        .stderr("");
}

#[cli_test]
fn empty_arguments_keep_separators(cx: &TestContext) {
    for (args, expected) in [
        (vec![""], "\n"),
        (vec!["-n", ""], ""),
        (vec!["", "é", ""], " é \n"),
    ] {
        cx.cmd()
            .args(args)
            .assert()
            .success()
            .stdout(expected)
            .stderr("");
    }
}

#[cli_test]
fn end_of_options_preserves_flag_like_text(cx: &TestContext) {
    cx.cmd()
        .args(["--", "-n", "--help"])
        .assert()
        .success()
        .stdout("-n --help\n")
        .stderr("");
}

#[cli_test]
fn unicode_and_backslashes_are_literal(cx: &TestContext) {
    cx.cmd()
        .args(["-n", "世界", r"\n\t"])
        .assert()
        .success()
        .stdout("世界 \\n\\t")
        .stderr("");
}

cli_testing::readme_example!(0, "hello world\n");

#[cfg(unix)]
#[cli_test]
fn preserves_non_unicode_operands(cx: &TestContext) {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
    cx.cmd()
        .arg(OsStr::from_bytes(b"\xfe"))
        .assert()
        .success()
        .stdout(b"\xfe\n".as_slice())
        .stderr("");
}
