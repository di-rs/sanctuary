use cli_testing::{TestContext, cli_test};
cli_testing::readme_example!(0, "Mounted on\n/\n");

#[cli_test]
fn root_capacity_is_consistent(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    let res = cx
        .cmd()
        .args(["--output=size,used,avail,pcent", "/"])
        .assert()
        .code(0)
        .stderr("");
    let text = std::str::from_utf8(&res.get_output().stdout)?;
    let cells: Vec<_> = text
        .lines()
        .nth(1)
        .ok_or("missing record")?
        .split_ascii_whitespace()
        .collect();
    let [size, used, avail, usage] = cells.as_slice() else {
        return Err("expected four cells".into());
    };
    let capacity = size.parse::<u128>()?;
    let used = used.parse::<u128>()?;
    let available = avail.parse::<u128>()?;
    let percent = usage.trim_end_matches('%').parse::<u128>()?;
    if capacity == 0 || used > capacity || available > capacity || percent > 100 {
        return Err("invalid capacity".into());
    }
    Ok(())
}

#[cli_test]
fn help_and_inode_output(cx: &TestContext) -> Result<(), Box<dyn std::error::Error>> {
    for (args, needle) in [
        (&["-i", "/"][..], "IUse%"),
        (&["--help"], "--human-readable"),
    ] {
        let res = cx.cmd().args(args).assert().code(0).stderr("");
        if !std::str::from_utf8(&res.get_output().stdout)?.contains(needle) {
            return Err("missing output label".into());
        }
    }
    Ok(())
}
