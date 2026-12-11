use cli_testing::{TestContext, cli_test};

#[cli_test]
fn readme_example(cx: &TestContext) -> cli_testing::Result<()> {
    let work = cx.workspace()?;
    work.copy_input("sessions.utmp", "buildins/users/tests/inputs/sessions.utmp")?;
    work.readme_cmd()?
        .assert()
        .success()
        .stdout("alfa zulu zulu\n")
        .stderr("");
    Ok(())
}

#[cli_test]
fn selects_layout_for_ambiguous_length(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    for (layout, stride) in [("linux32", 384), ("linux64", 400)] {
        let mut data = vec![0u8; 9600];
        let rec = data
            .chunks_exact_mut(stride)
            .next_back()
            .ok_or("missing record")?;
        rec.get_mut(..2)
            .ok_or("missing kind")?
            .copy_from_slice(&7_i16.to_ne_bytes());
        rec.get_mut(44..48)
            .ok_or("missing name")?
            .copy_from_slice(b"last");
        std::fs::write(dir.path().join("db"), data)?;
        dir.cmd()
            .args(["--format", layout, "db"])
            .assert()
            .code(0)
            .stdout("last\n")
            .stderr("");
    }
    Ok(())
}
