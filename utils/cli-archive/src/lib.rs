mod destination;

pub use destination::{ArchiveOperation, Destination};

use rustix::{
    fs::{AtFlags, Mode, OFlags, mkdirat, openat, unlinkat},
    io::Errno,
};
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs::File,
    io::{self, Seek, Write},
    os::{
        fd::AsFd,
        unix::fs::{MetadataExt, PermissionsExt},
    },
    path::{Component, Path, PathBuf},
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

fn open_directory(parent: &File, name: &OsStr) -> io::Result<File> {
    Ok(File::from(openat(
        parent,
        name,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?))
}

#[derive(Clone, Copy)]
pub enum Member {
    Directory(u32),
    File(u32),
}

struct DirectoryMode {
    identity: (u64, u64),
    mode: u32,
    explicit: bool,
    created_here: bool,
}

pub struct Extractor {
    root: File,
    explicit_mask: u32,
    implicit_mode: u32,
    directories: BTreeMap<PathBuf, DirectoryMode>,
}

/// Restore directory modes after processing the archive, including completed entries on error.
///
/// # Errors
/// Returns extraction or directory finalization errors.
pub fn extract_to<T>(
    root: File,
    explicit_mask: u32,
    implicit_mode: u32,
    read_entries: impl FnOnce(&mut Extractor) -> io::Result<T>,
) -> io::Result<T> {
    let mut extractor = Extractor {
        root,
        explicit_mask,
        implicit_mode,
        directories: BTreeMap::new(),
    };
    let result = read_entries(&mut extractor);
    let mut finalized = Ok(());
    // Path components sort before their extensions. Restore children while their parents are traversable.
    for (path, directory) in extractor.directories.into_iter().rev() {
        if result.is_err() && !directory.explicit {
            continue;
        }
        let restored = path
            .iter()
            .try_fold(extractor.root.try_clone()?, |parent, name| {
                open_directory(&parent, name)
            })
            .and_then(|handle| {
                let metadata = handle.metadata()?;
                if (metadata.dev(), metadata.ino()) != directory.identity {
                    return Err(io::Error::other("extraction directory changed"));
                }
                if metadata.mode() & 0o7777 != directory.mode {
                    handle.set_permissions(std::fs::Permissions::from_mode(directory.mode))?;
                }
                Ok(())
            });
        finalized = finalized.and(restored);
    }
    let value = result?;
    finalized?;
    Ok(value)
}

impl Extractor {
    /// Restore the tar `.` entry on the pinned extraction root after its children.
    ///
    /// # Errors
    /// Returns an error if the root's identity cannot be read.
    pub fn defer_root_mode(&mut self, mode: u32) -> io::Result<()> {
        let metadata = self.root.metadata()?;
        self.directories.insert(
            PathBuf::new(),
            DirectoryMode {
                identity: (metadata.dev(), metadata.ino()),
                mode: mode & 0o777 & !self.explicit_mask,
                explicit: true,
                created_here: false,
            },
        );
        Ok(())
    }

    fn directory(
        &mut self,
        parent: &File,
        path: &Path,
        name: &OsStr,
        create: bool,
        mode: Option<u32>,
    ) -> io::Result<File> {
        let created = create
            && match mkdirat(parent, name, Mode::from_raw_mode(0o700)) {
                Ok(()) => true,
                Err(Errno::EXIST) => false,
                Err(error) => return Err(error.into()),
            };
        let handle = open_directory(parent, name)?;
        if created || mode.is_some() || self.directories.contains_key(path) {
            let metadata = handle.metadata()?;
            let identity = (metadata.dev(), metadata.ino());
            let saved = self
                .directories
                .entry(path.to_owned())
                .or_insert_with(|| DirectoryMode {
                    identity,
                    mode: self.implicit_mode | (metadata.mode() & 0o7000),
                    explicit: false,
                    created_here: created,
                });
            if saved.identity != identity {
                return Err(io::Error::other("extraction directory changed"));
            }
            if let Some(mode) = mode {
                saved.mode = mode & 0o777 & !self.explicit_mask;
                saved.explicit = true;
            }
            let preserved_access = if saved.created_here {
                0
            } else {
                metadata.mode() & saved.mode & 0o077
            };
            let working_mode = 0o700 | preserved_access | (metadata.mode() & 0o7000);
            if metadata.mode() & 0o7777 != working_mode {
                handle.set_permissions(std::fs::Permissions::from_mode(working_mode))?;
            }
        }
        Ok(handle)
    }

    /// Extract one regular file or directory relative to the extraction root.
    ///
    /// # Errors
    /// Returns path, decompression, validation and filesystem errors. Existing files are preserved.
    pub fn extract(
        &mut self,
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
            return if matches!(kind, Member::Directory(_)) {
                Ok(())
            } else {
                Err(io::Error::other("missing member name"))
            };
        };
        let mut parent = self.root.try_clone()?;
        let mut relative = PathBuf::new();
        for name in parents {
            relative.push(name);
            parent = self.directory(&parent, &relative, name, create_parents, None)?;
        }
        let mode = match kind {
            Member::File(mode) => mode,
            Member::Directory(mode) => {
                relative.push(leaf);
                self.directory(&parent, &relative, leaf, true, Some(mode))?;
                return Ok(());
            }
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
            .and_then(|()| {
                output.set_permissions(std::fs::Permissions::from_mode(
                    mode & 0o777 & !self.explicit_mask,
                ))
            });
        if result.is_err() {
            let _ = unlinkat(&parent, *leaf, AtFlags::empty());
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn incomplete_archives_leave_unannounced_parents_private() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let result = extract_to(File::open(root)?, 0, 0o755, |extractor| {
            extractor.extract(
                Path::new("named/implicit/note"),
                Member::File(0o644),
                true,
                |out| out.write_all(b"record"),
            )?;
            if fs::metadata(root.join("named"))?.mode() & 0o777 != 0o700 {
                return Err(io::Error::other(
                    "directory was visible while populating it",
                ));
            }
            extractor.extract(Path::new("named"), Member::Directory(0o500), true, |_| {
                Ok(())
            })?;
            Err::<(), _>(io::Error::from(io::ErrorKind::UnexpectedEof))
        });
        if !result.is_err_and(|e| e.kind() == io::ErrorKind::UnexpectedEof)
            || fs::metadata(root.join("named"))?.mode() & 0o777 != 0o500
            || fs::metadata(root.join("named/implicit"))?.mode() & 0o777 != 0o700
        {
            return Err(io::Error::other(
                "partial extraction lost directory permissions",
            ));
        }
        fs::set_permissions(root.join("named"), fs::Permissions::from_mode(0o700))
    }
}
