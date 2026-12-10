cli_testing::readme_example!(0, "U2FuY3R1YXJ5\n");

use cli_testing::{TestContext, cli_test};

#[cli_test]
fn base58_preserves_leading_zeros(cx: &TestContext) {
    cx.cmd()
        .args(["--base58", "-w0"])
        .write_stdin(b"\0\0abcd".to_vec())
        .assert()
        .code(0)
        .stdout("113VNr6P")
        .stderr("");
    cx.cmd()
        .args(["--base58", "-d"])
        .write_stdin("113VNr6P")
        .assert()
        .code(0)
        .stdout(b"\0\0abcd".to_vec())
        .stderr("");
}

#[cli_test]
fn z85_rejects_overflow_and_partial_input(cx: &TestContext) {
    cx.cmd()
        .args(["--z85", "-d"])
        .write_stdin("#####")
        .assert()
        .code(1)
        .stdout("")
        .stderr("basenc: invalid input\n");
    cx.cmd()
        .arg("--z85")
        .write_stdin("abc")
        .assert()
        .code(1)
        .stdout("")
        .stderr("basenc: invalid input\n");
}
