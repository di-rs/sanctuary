use cli_testing::{TestContext, cli_test};
use std::{fs, path::Path, process::Command};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[cli_test]
fn readme_example(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    dir.copy_input("native.lz4", "buildins/lz4/tests/inputs/native.lz4")?;
    dir.readme_cmd()?
        .assert()
        .success()
        .stdout("build passed\n")
        .stderr("");
    Ok(())
}

#[cli_test]
fn linked_blocks_and_checksummed_concatenated_frames(cx: &TestContext) {
    let mut stream = Vec::from([0x50, 0x2a, 0x4d, 0x18, 3, 0, 0, 0, 1, 2, 3]);
    stream.extend_from_slice(include_bytes!("inputs/linked.lz4"));
    stream.extend_from_slice(include_bytes!("inputs/native.lz4"));
    let mut expected = (0..251u8).cycle().take(251_000).collect::<Vec<_>>();
    expected.extend_from_slice(b"build passed\n");
    cx.cmd()
        .arg("-dc")
        .write_stdin(stream)
        .assert()
        .success()
        .stdout(expected)
        .stderr("");
}

#[cli_test]
fn upstream_decodes_original_encoder(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    let native = ["/usr/bin/lz4", "/opt/homebrew/bin/lz4"]
        .into_iter()
        .map(Path::new)
        .find(|p| p.is_file());
    let encoded = dir.path().join("encoded.lz4");
    for size in [0, 1, 12, 65_535, 65_536, 65_537, 262_144] {
        let data = (0..241u8).cycle().take(size).collect::<Vec<_>>();
        cx.cmd()
            .arg("-zqf")
            .arg("-")
            .arg(&encoded)
            .write_stdin(data.clone())
            .assert()
            .success()
            .stdout("")
            .stderr("");
        cx.cmd()
            .arg("-dc")
            .arg(&encoded)
            .assert()
            .success()
            .stdout(data.clone());
        if let Some(native) = native {
            let decoded = Command::new(native).arg("-dc").arg(&encoded).output()?;
            if !decoded.status.success() || decoded.stdout != data {
                return Err("native decoder rejected encoded frame".into());
            }
        }
        if size >= 65_535 && fs::metadata(&encoded)?.len() > 4_000 {
            return Err("compressible blocks were stored verbatim".into());
        }
    }
    Ok(())
}

#[cli_test]
fn rejects_bad_checksums_and_preserves_destination(cx: &TestContext) -> Result<()> {
    let dir = cx.workspace()?;
    let file = dir.path().join("old");
    fs::write(&file, b"keep")?;
    let good = include_bytes!("inputs/linked.lz4");
    for byte in [14, 20, good.len().saturating_sub(1)] {
        let mut corrupt = good.to_vec();
        *corrupt.get_mut(byte).ok_or("missing checksum or payload")? ^= 0x7f;
        cx.cmd()
            .arg("-df")
            .arg("-")
            .arg(&file)
            .write_stdin(corrupt)
            .assert()
            .code(1)
            .stdout("");
        if fs::read(&file)? != b"keep" {
            return Err("changed destination after failure".into());
        }
    }
    cx.cmd().arg("-zf").arg(&file).arg(&file).assert().code(1);
    Ok(())
}
