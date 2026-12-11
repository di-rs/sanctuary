#![doc = include_str!("../README.md")]

use std::{
    io,
    path::{Path, PathBuf},
};
#[derive(Clone)]
pub struct Mount {
    pub device_number: Option<String>,
    pub source: String,
    pub target: PathBuf,
    pub kind: String,
    pub options: String,
    pub root: PathBuf,
}

fn unescape(bytes: &[u8]) -> Vec<u8> {
    let mut input = bytes;
    let mut output = Vec::new();
    while let [head, tail @ ..] = input {
        if *head == b'\\'
            && let [a, b, c, rest @ ..] = tail
            && [a, b, c].iter().all(|d| (b'0'..=b'7').contains(d))
        {
            let value = (u16::from(a & 7) << 6) | (u16::from(b & 7) << 3) | u16::from(c & 7);
            if let Ok(value) = u8::try_from(value) {
                output.push(value);
                input = rest;
                continue;
            }
        }
        output.push(*head);
        input = tail;
    }
    output
}

fn linux_mount(line: &[u8]) -> Option<Mount> {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};
    let mut fields = line.split(|&byte| byte == b' ');
    let device_number = std::str::from_utf8(fields.nth(2)?).ok()?.to_owned();
    let root = PathBuf::from(OsString::from_vec(unescape(fields.next()?)));
    let target = PathBuf::from(OsString::from_vec(unescape(fields.next()?)));
    let vfs = std::str::from_utf8(fields.next()?).ok()?;
    fields.find(|field| *field == b"-")?;
    let kind = String::from_utf8_lossy(fields.next()?).into_owned();
    let source = String::from_utf8_lossy(&unescape(fields.next()?)).into_owned();
    let fs = std::str::from_utf8(fields.next()?).ok()?;
    let mut options = vfs.split(',').collect::<Vec<_>>();
    for flag in fs.split(',') {
        if !options.contains(&flag) && !matches!(flag, "ro" | "rw") {
            options.push(flag);
        }
    }
    Some(Mount {
        device_number: Some(device_number),
        root,
        options: options.join(","),
        source,
        target,
        kind,
    })
}

/// # Errors
/// Returns an error for an unreadable stream or a malformed mountinfo record.
pub fn read_mountinfo(reader: impl io::BufRead) -> io::Result<Vec<Mount>> {
    reader
        .split(b'\n')
        .filter_map(|line| match line {
            Ok(bytes) if bytes.is_empty() => None,
            Ok(bytes) => Some(linux_mount(&bytes).ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, "invalid mountinfo record")
            })),
            Err(error) => Some(Err(error)),
        })
        .collect()
}

#[cfg(target_os = "linux")]
/// # Errors
/// Returns an error when the system mount table cannot be read.
pub fn list() -> io::Result<Vec<Mount>> {
    read_mountinfo(io::BufReader::new(std::fs::File::open(
        "/proc/self/mountinfo",
    )?))
}

#[cfg(target_os = "linux")]
/// # Errors
/// Returns an error when the path or its enclosing mount cannot be resolved.
pub fn containing(path: &Path, mounts: &[Mount]) -> io::Result<Mount> {
    let absolute = std::fs::canonicalize(path)?;
    mounts
        .iter()
        .filter(|mount| absolute.starts_with(&mount.target))
        .max_by_key(|mount| mount.target.as_os_str().len())
        .cloned()
        .ok_or_else(|| io::Error::other("no matching mount record"))
}

#[cfg(target_os = "macos")]
/// # Errors
/// Returns an error when the path or its enclosing mount cannot be resolved.
pub fn containing(path: &Path, _mounts: &[Mount]) -> io::Result<Mount> {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};
    fn bytes(chars: &[i8]) -> Vec<u8> {
        chars
            .iter()
            .take_while(|&&c| c != 0)
            .flat_map(|c| c.to_ne_bytes())
            .collect()
    }
    let info = rustix::fs::statfs(path)?;
    Ok(Mount {
        device_number: None,
        options: if info.f_flags & 1 == 0 { "rw" } else { "ro" }.to_owned(),
        root: PathBuf::from("/"),
        source: String::from_utf8_lossy(&bytes(&info.f_mntfromname)).into_owned(),
        target: PathBuf::from(OsString::from_vec(bytes(&info.f_mntonname))),
        kind: String::from_utf8_lossy(&bytes(&info.f_fstypename)).into_owned(),
    })
}

#[cfg(target_os = "macos")]
/// # Errors
/// Returns an error when the system mount table cannot be read.
pub fn list() -> io::Result<Vec<Mount>> {
    use sysinfo::{DiskRefreshKind, Disks};
    let disks = Disks::new_with_refreshed_list_specifics(DiskRefreshKind::nothing())
        .map_err(io::Error::other)?;
    let mut mounts = vec![containing(Path::new("/"), &[])?];
    for disk in &disks {
        let mount = containing(disk.mount_point(), &[])?;
        if !mounts.iter().any(|m| m.target == mount.target) {
            mounts.push(mount);
        }
    }
    Ok(mounts)
}

#[must_use]
pub const fn device_numbers(id: u64) -> (u64, u64) {
    #[cfg(target_vendor = "apple")]
    {
        (id >> 24, id & 0xff_ffff)
    }
    #[cfg(not(target_vendor = "apple"))]
    {
        (
            ((id >> 8) & 0xfff) | ((id >> 32) & 0xffff_f000),
            (id & 0xff) | ((id >> 12) & 0xffff_ff00),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_mountinfo_escaped_paths_and_optional_fields() -> Result<(), Box<dyn std::error::Error>>
    {
        let mount =
            linux_mount(b"32 27 8:1 / /some\\040dir rw shared:5 - ext4 /dev/mapper/a\\134b rw")
                .ok_or("unparsed record")?;
        if mount.target != Path::new("/some dir")
            || mount.source != "/dev/mapper/a\\b"
            || mount.kind != "ext4"
        {
            return Err("incorrect decoded mount information".into());
        }
        Ok(())
    }
}
