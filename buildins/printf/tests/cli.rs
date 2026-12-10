cli_testing::readme_example!(0, "build=0007\ntest=0019\n");

#[cfg(target_os = "macos")]
#[cli_testing::cli_test]
fn encodes_representable_characters_in_latin9(cx: &cli_testing::TestContext) {
    cx.cmd()
        .env("LC_ALL", "de_DE.ISO8859-15")
        .args([r"\u00e9:%b", r"\u20ac:\U0001f600"])
        .assert()
        .code(0)
        .stdout(&b"\xe9:\xa4:\\U0001F600"[..])
        .stderr("");
}

#[cfg(target_env = "musl")]
#[cli_testing::cli_test]
fn named_musl_locales_encode_unicode_as_utf8(cx: &cli_testing::TestContext) {
    cx.cmd()
        .env("LC_ALL", "en_US.ISO8859-1")
        .args([r"\u00e9:%b", r"\U0001f600"])
        .assert()
        .code(0)
        .stdout("é:😀")
        .stderr("");
}
