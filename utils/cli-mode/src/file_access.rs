//! Preserve the access policy of an existing regular file during replacement.
use std::{
    fs::{File, Metadata, Permissions},
    io,
    os::unix::fs::{MetadataExt, fchown},
};

/// Check that an input still has its original identity, contents metadata, and permissions.
#[must_use]
pub fn same_snapshot(before: &Metadata, after: &Metadata) -> bool {
    before.dev() == after.dev()
        && before.ino() == after.ino()
        && before.len() == after.len()
        && before.mtime() == after.mtime()
        && before.mtime_nsec() == after.mtime_nsec()
        && before.ctime() == after.ctime()
        && before.ctime_nsec() == after.ctime_nsec()
        && before.mode() == after.mode()
        && before.uid() == after.uid()
        && before.gid() == after.gid()
}

/// Apply the source owner, group, Linux access ACL and selected final mode to an unpublished file.
///
/// # Errors
/// Returns an error if ownership, ACLs or permissions cannot be reproduced.
pub fn copy(source: &File, staged: &File, permissions: Permissions) -> io::Result<()> {
    let source_meta = source.metadata()?;
    let staged_meta = staged.metadata()?;
    if (source_meta.uid(), source_meta.gid()) != (staged_meta.uid(), staged_meta.gid()) {
        fchown(staged, Some(source_meta.uid()), Some(source_meta.gid()))?;
    }
    #[cfg(target_os = "linux")]
    copy_acl(source, staged)?;
    // chmod also applies the caller's chosen group mask to the installed ACL.
    staged.set_permissions(permissions)
}

#[cfg(target_os = "linux")]
fn copy_acl(source: &File, staged: &File) -> io::Result<()> {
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

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};
    use xattr::FileExt;

    #[test]
    fn copied_acl_uses_the_final_mask_and_replaces_parent_defaults() -> io::Result<()> {
        const ACCESS: &str = "system.posix_acl_access";
        let dir = tempfile::tempdir()?;
        let source = File::create(dir.path().join("source"))?;
        let parent = File::open(dir.path())?;
        let mut acl = 2_u32.to_le_bytes().to_vec();
        for (tag, bits, id) in [
            (1_u16, 6_u16, u32::MAX),
            (2, 4, 65534),
            (4, 0, u32::MAX),
            (16, 4, u32::MAX),
            (32, 0, u32::MAX),
        ] {
            acl.extend(tag.to_le_bytes());
            acl.extend(bits.to_le_bytes());
            acl.extend(id.to_le_bytes());
        }
        if let Err(error) = parent.set_xattr("system.posix_acl_default", &acl) {
            if error.kind() == io::ErrorKind::Unsupported {
                return Ok(());
            }
            return Err(error);
        }
        let staged = File::create(dir.path().join("staged"))?;
        copy(&source, &staged, Permissions::from_mode(0o640))?;
        if staged.get_xattr(ACCESS)?.is_some() {
            return Err(io::Error::other("unexpected inherited access ACL"));
        }
        source.set_xattr(ACCESS, &acl)?;
        copy(&source, &staged, Permissions::from_mode(0o600))?;
        // Linux reapplies the group mode to the ACL mask while retaining named entries.
        source.set_permissions(Permissions::from_mode(0o600))?;
        if staged.get_xattr(ACCESS)? != source.get_xattr(ACCESS)?
            || fs::metadata(dir.path().join("staged"))?.mode() & 0o777 != 0o600
        {
            return Err(io::Error::other("access ACL or final mode changed"));
        }
        Ok(())
    }
}
