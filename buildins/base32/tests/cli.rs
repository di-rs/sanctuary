cli_testing::readme_example!(0, "KNQW4Y3UOVQXE6I=\n");

use cli_testing::{TestContext, cli_test};

#[cli_test]
fn unpadded_final_record_requires_zero_trailing_bits(cx: &TestContext) {
    cx.cmd()
        .arg("-d")
        .write_stdin("MY")
        .assert()
        .code(0)
        .stdout("f")
        .stderr("");
    cx.cmd()
        .arg("-d")
        .write_stdin("MZ")
        .assert()
        .code(1)
        .stdout("f")
        .stderr("base32: invalid input\n");
}
