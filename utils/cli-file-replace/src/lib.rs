//! Publish file edits from a verified input snapshot.
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::Path,
};

fn identity(meta: &fs::Metadata) -> (u64, u64, u64, i64, i64) {
    (
        meta.dev(),
        meta.ino(),
        meta.len(),
        meta.mtime(),
        meta.mtime_nsec(),
    )
}

/// Stage the bytes beside the destination, copying the input's ordinary mode bits.
/// In-place edits recheck the input's identity and timestamps before the rename.
///
/// # Errors
/// Returns an error when staging, validation, or publication fails.
pub fn replace(input: &Path, dest: &Path, before: &fs::Metadata, bytes: &[u8]) -> io::Result<()> {
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    staged.write_all(bytes)?;
    staged
        .as_file()
        .set_permissions(fs::Permissions::from_mode(before.mode() & 0o777))?;
    if input == dest && identity(before) != identity(&fs::symlink_metadata(input)?) {
        return Err(io::Error::other("input changed during modification"));
    }
    staged.persist(dest)?;
    Ok(())
}
