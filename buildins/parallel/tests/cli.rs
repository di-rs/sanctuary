use cli_testing::{TestContext, cli_test};

cli_testing::readme_example!(0, "1:main\n2:cli\n");

#[cli_test]
fn delayed_first_job_keeps_groups_together(cx: &TestContext) {
    cx.cmd()
        .args([
            "-kj2",
            "if test {} = slow; then sleep .1; fi; printf '%s\\n' {} {}",
            ":::",
            "slow",
            "fast",
            "last",
        ])
        .assert()
        .success()
        .stdout("slow\nslow\nfast\nfast\nlast\nlast\n");
}

#[cli_test]
fn replacement_preserves_non_utf8_and_shell_bytes(cx: &TestContext) {
    cx.cmd()
        .args(["-0k", "printf '%s' {}"])
        .write_stdin(b"\xff\x00$(echo surprise)\x00".to_vec())
        .assert()
        .success()
        .stdout(b"\xff$(echo surprise)".to_vec());
}

#[cli_test]
fn replacements_preserve_the_job_environment_and_shell_arguments(
    cx: &TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let script = r#"printf '%s\n' "$0" "$#" > "{}"
env | grep '^_sanctuary_parallel_'"#;
    dir.cmd()
        .env("PARALLEL_SHELL", "/bin/sh")
        .env("_sanctuary_parallel_item", "caller")
        .args(["-j1", script, ":::", "Mia's note.txt"])
        .assert()
        .success()
        .stdout("_sanctuary_parallel_item=caller\n")
        .stderr("");
    if std::fs::read(dir.path().join("Mia's note.txt"))? != b"/bin/sh\n0\n" {
        return Err("job shell received extra positional arguments or a different name".into());
    }
    Ok(())
}

#[cli_test]
fn nested_shell_words_use_their_own_quotes(cx: &TestContext) {
    let template = r#"# A comment's quotes and {} belong to the comment.
printf '<%s>\n' "$(printf '%s' 'file:{/}')""#;
    cx.cmd()
        .env("PARALLEL_SHELL", "/bin/sh")
        .args(["-j1", template, ":::", "dir/Mia's notes.txt"])
        .assert()
        .success()
        .stdout("<file:Mia's notes.txt>\n")
        .stderr("");
}
