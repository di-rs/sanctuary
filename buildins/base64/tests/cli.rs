cli_testing::readme_example!(0, "U2FuY3R1YXJ5\n");

use cli_testing::{TestContext, cli_test};

#[cli_test]
fn decodes_concatenated_members_and_rejects_noncanonical_trailing_bits(cx: &TestContext) {
    cx.cmd()
        .arg("-d")
        .write_stdin("Zg==Zw==")
        .assert()
        .code(0)
        .stdout("fg")
        .stderr("");
    cx.cmd()
        .arg("-d")
        .write_stdin("Zh==")
        .assert()
        .code(1)
        .stdout("f")
        .stderr("base64: invalid input\n");
}

#[cli_test]
fn unpadded_final_record_requires_zero_trailing_bits(cx: &TestContext) {
    cx.cmd()
        .arg("-d")
        .write_stdin("Zg")
        .assert()
        .code(0)
        .stdout("f")
        .stderr("");
    cx.cmd()
        .arg("-d")
        .write_stdin("Zh")
        .assert()
        .code(1)
        .stdout("f")
        .stderr("base64: invalid input\n");
}
