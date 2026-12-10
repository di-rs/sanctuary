use cli_testing::TestContext;
use std::{
    fs, io,
    os::unix::fs::{MetadataExt, PermissionsExt, chown},
    path::Path,
    process::Command,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn exchange(cx: &TestContext, reference: &str, upstream: &[u8]) -> Result<()> {
    let data = b"alpha\0\xff\nbeta\n";
    let dir = cx.workspace()?;
    let candidate = cx
        .cmd()
        .write_stdin(data.as_slice())
        .assert()
        .success()
        .stderr("");
    let encoded = dir.path().join("archive");
    fs::write(&encoded, &candidate.get_output().stdout)?;
    let decoded = Command::new(reference).arg("-dc").arg(&encoded).output()?;
    if !decoded.status.success() || decoded.stdout != data {
        return Err(io::Error::other(format!(
            "reference decoder failed: {}",
            String::from_utf8_lossy(&decoded.stderr)
        ))
        .into());
    }
    let double = [upstream, upstream].concat();
    cx.cmd()
        .arg("-dc")
        .write_stdin(double)
        .assert()
        .success()
        .stdout(data.repeat(2))
        .stderr("");
    cx.cmd()
        .arg("-t")
        .write_stdin(upstream.to_vec())
        .assert()
        .success()
        .stdout("")
        .stderr("");
    Ok(())
}

pub fn readme(cx: &TestContext, suffix: &str, reference: &str) -> Result<()> {
    let dir = cx.workspace()?;
    dir.readme_cmd()?.assert().success().stdout("").stderr("");
    let input = dir.path().join("log.txt");
    let encoded = dir.path().join(format!("log.txt{suffix}"));
    let original = fs::read(input)?;
    let decoded = Command::new(reference).arg("-dc").arg(encoded).output()?;
    if !decoded.status.success()
        || decoded.stdout != b"build output\n"
        || original != decoded.stdout
    {
        return Err("reference decoder failed to recover README example".into());
    }
    Ok(())
}

pub fn files(cx: &TestContext, suffix: &str, keep_default: bool, upstream: &[u8]) -> Result<()> {
    let dir = cx.workspace()?;
    let input = dir.path().join("input");
    let encoded = dir.path().join(format!("input{suffix}"));
    fs::write(&input, b"new contents")?;
    fs::write(&encoded, b"existing")?;
    cx.cmd().arg(&input).assert().code(1).stdout("");
    verify(&encoded, b"existing")?;
    verify(&input, b"new contents")?;
    fs::remove_file(&encoded)?;
    if let Err(error) = chown(&input, Some(12345), Some(12346))
        && error.kind() != io::ErrorKind::PermissionDenied
    {
        return Err(error.into());
    }
    fs::set_permissions(&input, fs::Permissions::from_mode(0o600))?;
    let original = fs::metadata(&input)?;
    cx.cmd().arg(&input).assert().success().stderr("");
    if input.exists() != keep_default {
        return Err("incorrect input retention after successful compression".into());
    }
    if keep_default {
        fs::remove_file(&input)?;
    }
    cx.cmd()
        .arg("-dk")
        .arg(&encoded)
        .assert()
        .success()
        .stdout("")
        .stderr("");
    verify(&input, b"new contents")?;
    for path in [&encoded, &input] {
        let metadata = fs::metadata(path)?;
        if (
            metadata.uid(),
            metadata.gid(),
            metadata.mode(),
            metadata.modified()?,
        ) != (
            original.uid(),
            original.gid(),
            original.mode(),
            original.modified()?,
        ) {
            return Err(format!("file conversion changed metadata for {}", path.display()).into());
        }
    }
    let shortened = upstream.split_last().ok_or("reference fixture is empty")?.1;
    fs::write(&encoded, shortened)?;
    cx.cmd()
        .arg("-df")
        .arg(&encoded)
        .assert()
        .code(1)
        .stdout("");
    verify(&input, b"new contents")?;
    verify(&encoded, shortened)?;
    cx.cmd().arg("-t").arg(&encoded).assert().code(1).stdout("");
    Ok(())
}

fn verify(path: &Path, bytes: &[u8]) -> Result<()> {
    if fs::read(path)? == bytes {
        Ok(())
    } else {
        Err(format!("unexpected contents of {}", path.display()).into())
    }
}

#[cfg(target_os = "linux")]
pub fn access_acls(cx: &TestContext, suffix: &str) -> Result<()> {
    use xattr::FileExt;
    let dir = cx.workspace()?;
    let root = dir.path();
    let access = "system.posix_acl_access";
    let acl = include_bytes!("tests/inputs/access.acl");
    let plain = root.join("plain");
    let named = root.join("named");
    for path in [&plain, &named] {
        fs::write(path, b"record")?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o640))?;
    }
    let directory = fs::File::open(root)?;
    if let Err(error) = directory.set_xattr("system.posix_acl_default", acl) {
        if error.kind() == io::ErrorKind::Unsupported {
            return Ok(());
        }
        return Err(error.into());
    }
    fs::File::open(&named)?.set_xattr(access, acl)?;
    for (name, expected) in [("plain", None), ("named", Some(acl.as_slice()))] {
        let input = root.join(name);
        let encoded = root.join(format!("{name}{suffix}"));
        dir.cmd().args(["-k", name]).assert().success();
        fs::remove_file(&input)?;
        dir.cmd().arg("-dk").arg(&encoded).assert().success();
        for path in [&input, &encoded] {
            if fs::File::open(path)?.get_xattr(access)?.as_deref() != expected {
                return Err(
                    format!("file conversion changed the ACL on {}", path.display()).into(),
                );
            }
        }
        verify(&input, b"record")?;
    }
    Ok(())
}
