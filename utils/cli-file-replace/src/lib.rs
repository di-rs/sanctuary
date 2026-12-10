//! Publish file edits from a verified input snapshot.
use rustix::fs::{Mode, OFlags, open};
use std::{
    fs::{self, File},
    io::{self, Write},
    os::unix::fs::{MetadataExt, PermissionsExt, fchown},
    path::Path,
};

fn same_snapshot(left: &fs::Metadata, right: &fs::Metadata) -> bool {
    left.dev() == right.dev()
        && left.ino() == right.ino()
        && left.len() == right.len()
        && left.mode() == right.mode()
        && left.uid() == right.uid()
        && left.gid() == right.gid()
        && left.mtime() == right.mtime()
        && left.mtime_nsec() == right.mtime_nsec()
        && left.ctime() == right.ctime()
        && left.ctime_nsec() == right.ctime_nsec()
}

/// Open a regular input without following a symbolic link or blocking on a FIFO.
///
/// # Errors
/// Returns an error if the input cannot be opened or is not a regular file.
pub fn open_regular(input: &Path) -> io::Result<File> {
    let source = File::from(open(
        input,
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK,
        Mode::empty(),
    )?);
    if !source.metadata()?.is_file() {
        return Err(io::Error::other("expected a regular input file"));
    }
    Ok(source)
}

#[cfg(target_os = "linux")]
fn copy_access_acl(source: &File, staged: &File) -> io::Result<()> {
    use xattr::FileExt;
    const ACCESS: &str = "system.posix_acl_access";
    let read = |file: &File| match file.get_xattr(ACCESS) {
        Err(err) if err.kind() == io::ErrorKind::Unsupported => Ok(None),
        result => result,
    };
    if let Some(acl) = read(source)? {
        staged.set_xattr(ACCESS, &acl)?;
    } else if read(staged)?.is_some() {
        staged.remove_xattr(ACCESS)?;
    }
    Ok(())
}

/// Stage new bytes with the input's ordinary mode bits. In-place edits also
/// preserve ownership and Linux access ACLs, and recheck the original snapshot.
///
/// # Errors
/// Returns an error when staging, validation, or publication fails.
pub fn replace(
    input: &Path,
    dest: &Path,
    source: &File,
    before: &fs::Metadata,
    bytes: &[u8],
) -> io::Result<()> {
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let in_place = input == dest
        || fs::symlink_metadata(dest)
            .is_ok_and(|m| m.dev() == before.dev() && m.ino() == before.ino());
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    staged.write_all(bytes)?;
    let output = staged.as_file();
    if in_place {
        let new = output.metadata()?;
        if (new.uid(), new.gid()) != (before.uid(), before.gid()) {
            fchown(output, Some(before.uid()), Some(before.gid()))?;
        }
        #[cfg(target_os = "linux")]
        copy_access_acl(source, output)?;
    }
    output.set_permissions(fs::Permissions::from_mode(before.mode() & 0o777))?;
    if in_place
        && (!same_snapshot(before, &source.metadata()?)
            || !same_snapshot(before, &fs::symlink_metadata(dest)?))
    {
        return Err(io::Error::other("input changed during modification"));
    }
    staged.persist(dest)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changed_input_permissions_stop_publication() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("input");
        fs::write(&path, b"before")?;
        let source = open_regular(&path)?;
        source.set_permissions(fs::Permissions::from_mode(0o640))?;
        let before = source.metadata()?;
        let mut mode = before.permissions();
        mode.set_mode(0o600);
        source.set_permissions(mode)?;
        if replace(&path, &path, &source, &before, b"after").is_ok()
            || fs::read(&path)? != b"before"
        {
            return Err(io::Error::other("a stale source snapshot was published"));
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn copies_the_access_acl_and_clears_an_inherited_acl() -> io::Result<()> {
        use xattr::FileExt;
        const ACCESS: &str = "system.posix_acl_access";
        let mut acl = 2_u32.to_le_bytes().to_vec();
        for (tag, permissions, id) in [
            (1_u16, 6_u16, u32::MAX),
            (2, 4, 65534),
            (4, 0, u32::MAX),
            (16, 4, u32::MAX),
            (32, 0, u32::MAX),
        ] {
            acl.extend(tag.to_le_bytes());
            acl.extend(permissions.to_le_bytes());
            acl.extend(id.to_le_bytes());
        }
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("input");
        fs::write(&path, b"old")?;
        let directory = File::open(dir.path())?;
        if let Err(error) = directory.set_xattr("system.posix_acl_default", &acl) {
            if error.kind() == io::ErrorKind::Unsupported {
                return Ok(());
            }
            return Err(error);
        }
        for extended in [false, true] {
            let source = open_regular(&path)?;
            if extended {
                source.set_xattr(ACCESS, &acl)?;
            } else {
                source.set_permissions(fs::Permissions::from_mode(0o640))?;
            }
            let before = source.metadata()?;
            let wanted_acl = source.get_xattr(ACCESS)?;
            replace(&path, &path, &source, &before, b"new data")?;
            let published = open_regular(&path)?;
            let actual = published.metadata()?;
            if published.get_xattr(ACCESS)? != wanted_acl
                || (actual.uid(), actual.gid(), actual.mode())
                    != (before.uid(), before.gid(), before.mode())
                || fs::read(&path)? != b"new data"
            {
                return Err(io::Error::other("published metadata or contents differ"));
            }
        }
        Ok(())
    }
}
