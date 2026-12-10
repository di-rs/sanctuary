use cli_testing::{TestContext, cli_test};
cli_testing::readme_example!(0, "2\n");

#[cli_test]
fn rejects_invalid_documents(cx: &TestContext) {
    for input in [
        "<a>",
        "<a></b>",
        "before<a/>",
        "<a/><b/>",
        "<a x='1' x='2'/>",
        "<a>&undefined;</a>",
        "<a>&#0;</a>",
        "<!DOCTYPE a SYSTEM 'absent'><a/>",
        "<9a/>",
        "<a><!--broken--comment--></a>",
        "<a x='<bad'/>",
    ] {
        cx.cmd()
            .args(["--noout", "-"])
            .write_stdin(input)
            .assert()
            .code(1)
            .stdout("");
    }
}

#[cli_test]
fn rejects_unsupported_query(cx: &TestContext) {
    cx.cmd()
        .args(["--xpath", "count(//entry[1])", "-"])
        .write_stdin("<entry/>")
        .assert()
        .code(10)
        .stdout("");
}
