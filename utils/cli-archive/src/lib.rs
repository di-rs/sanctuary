use rustix::{
    fs::{AtFlags, Mode, OFlags, mkdirat, openat, unlinkat},
    io::Errno,
};
use std::{
    fs::File,
    io::{self, Seek, Write},
    os::{
        fd::AsFd,
        unix::fs::{MetadataExt, PermissionsExt},
    },
    path::{Component, Path},
};

/// Identify an archive written through a shell redirect so writers can skip it.
///
/// # Errors
/// Returns an error when the stdout descriptor cannot be inspected.
pub fn redirected_stdout_identity() -> io::Result<Option<(u64, u64)>> {
    let file = File::from(io::stdout().as_fd().try_clone_to_owned()?);
    let meta = file.metadata()?;
    Ok(meta.is_file().then(|| (meta.dev(), meta.ino())))
}

fn directory(parent: &File, name: &std::ffi::OsStr, create: bool) -> io::Result<File> {
    if create {
        match mkdirat(parent, name, Mode::from_raw_mode(0o755)) {
            Ok(()) | Err(Errno::EXIST) => (),
            Err(error) => return Err(error.into()),
        }
    }
    Ok(File::from(openat(
        parent,
        name,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?))
}

#[derive(Clone, Copy)]
pub enum Member {
    Directory,
    File(u32),
}

/// Extract one regular file or directory relative to an open directory.
///
/// # Errors
/// Returns path, decompression, validation and filesystem errors. Existing files are preserved.
pub fn extract(
    root: &File,
    path: &Path,
    kind: Member,
    create_parents: bool,
    contents: impl FnOnce(&mut dyn Write) -> io::Result<()>,
) -> io::Result<()> {
    let components = path
        .components()
        .filter(|c| *c != Component::CurDir)
        .map(|c| {
            if let Component::Normal(name) = c {
                Ok(name)
            } else {
                Err(io::Error::other(format!(
                    "{}: expected a relative member path",
                    path.display()
                )))
            }
        })
        .collect::<io::Result<Vec<_>>>()?;
    let Some((leaf, parents)) = components.split_last() else {
        return if matches!(kind, Member::Directory) {
            Ok(())
        } else {
            Err(io::Error::other("missing member name"))
        };
    };
    let mut parent = root.try_clone()?;
    for name in parents {
        parent = directory(&parent, name, create_parents)?;
    }
    let Member::File(mode) = kind else {
        directory(&parent, leaf, true)?;
        return Ok(());
    };

    let mut spool = tempfile::spooled_tempfile(1024 * 1024);
    contents(&mut spool)?;
    spool.rewind()?;
    let mut output = File::from(openat(
        &parent,
        *leaf,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::from_raw_mode(0o600),
    )?);
    let result = io::copy(&mut spool, &mut output)
        .and_then(|_| output.flush())
        .and_then(|()| output.set_permissions(std::fs::Permissions::from_mode(mode & 0o777)));
    if result.is_err() {
        let _ = unlinkat(&parent, *leaf, AtFlags::empty());
    }
    result
}
