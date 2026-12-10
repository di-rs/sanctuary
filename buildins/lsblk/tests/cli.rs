cli_testing::readme_example!(0, "disk0 1048576 disk\n");

#[cli_testing::cli_test]
fn decodes_mountinfo_escapes_for_json(
    cx: &cli_testing::TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = cx.workspace()?;
    let disk = dir.path().join("sys/block/disk0");
    std::fs::create_dir_all(&disk)?;
    std::fs::write(disk.join("dev"), "8:0\n")?;
    std::fs::write(disk.join("size"), "1\n")?;
    let proc = dir.path().join("proc/self");
    std::fs::create_dir_all(&proc)?;
    std::fs::write(
        proc.join("mountinfo"),
        r"1 0 8:0 / /tab\011line\012end rw - ext4 /dev/disk0 rw",
    )?;
    let result = dir
        .cmd()
        .args(["--sysroot", ".", "-J", "-o", "MOUNTPOINT,MOUNTPOINTS"])
        .assert()
        .code(0)
        .stderr("");
    let output: serde_json::Value = serde_json::from_slice(&result.get_output().stdout)?;
    if output["blockdevices"][0]["mountpoint"] != "/tab\tline\nend"
        || output["blockdevices"][0]["mountpoints"] != serde_json::json!(["/tab\tline\nend"])
    {
        return Err(format!("wrong decoded mount paths: {output}").into());
    }
    Ok(())
}
