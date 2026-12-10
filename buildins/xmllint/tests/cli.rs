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
        "<a>]]></a>",
        "<?xml version='1.0' standalone='sometimes'?><a/>",
        "<?xml version='1.0' standalone='yes' encoding='utf-8'?><a/>",
        "<?xml version='1.0'version='1.0'?><a/>",
        "<?xml version='1.0' extra='yes'?><a/>",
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

#[cli_test]
fn accepts_escaped_delimiter_and_ordered_declaration(cx: &TestContext) {
    for decl in [
        "<?xml version='1.0' standalone='no'?>",
        "<?xml version = '1.0' encoding='uTf-8' standalone='yes' ?>",
    ] {
        cx.cmd()
            .args(["--xpath", "string(/a)", "-"])
            .write_stdin(format!("{decl}<a>]]&gt;</a>"))
            .assert()
            .code(0)
            .stdout("]]>\n")
            .stderr("");
    }
}

#[cli_test]
fn checks_processing_instruction_targets(cx: &TestContext) {
    for input in ["<?123?><a/>", "<a><?bad=name?></a>", "<a/><?xMl?>"] {
        cx.cmd()
            .args(["--noout", "-"])
            .write_stdin(input)
            .assert()
            .code(1)
            .stdout("")
            .stderr("xmllint: -: invalid processing instruction target\n");
    }
    cx.cmd()
        .args(["--xpath", "string(/a)", "-"])
        .write_stdin("<?xml-stylesheet type='text/xsl'?><a>one<?π ok?>two</a>")
        .assert()
        .code(0)
        .stdout("onetwo\n")
        .stderr("");
}
