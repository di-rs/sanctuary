use rustix::fs::{Mode, OFlags, open};
use std::{
    fs::{self, File, Metadata, Permissions},
    io,
    os::unix::fs::{FileExt, MetadataExt, PermissionsExt, fchown},
    path::Path,
};
use tempfile::NamedTempFile;

/// Access metadata used when publishing a named archive.
pub struct Destination {
    operation: ArchiveOperation,
    entry: Option<Metadata>,
    linked_target: Option<Metadata>,
    regular: Option<File>,
}

/// Whether the caller replaces the output or reads it to update existing members.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ArchiveOperation {
    /// Create a new archive, retaining ordinary access permissions on replacement.
    Create,
    /// Update an existing archive, retaining its permission bits.
    Update,
}

fn unchanged(a: &Metadata, b: &Metadata) -> bool {
    a.dev() == b.dev()
        && a.ino() == b.ino()
        && a.ctime() == b.ctime()
        && a.ctime_nsec() == b.ctime_nsec()
        && a.len() == b.len()
        && a.mode() == b.mode()
        && a.uid() == b.uid()
        && a.gid() == b.gid()
}

fn changed() -> io::Error {
    io::Error::other("archive destination changed during creation")
}

impl Destination {
    /// Capture the destination before beginning to write the archive.
    ///
    /// # Errors
    /// Returns an error when the destination cannot be inspected or written.
    pub fn inspect(path: &Path, operation: ArchiveOperation) -> io::Result<Self> {
        let entry = match fs::symlink_metadata(path) {
            Ok(entry) => Some(entry),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let follow = operation == ArchiveOperation::Update
            && entry.as_ref().is_some_and(Metadata::is_symlink);
        let linked_target = if follow {
            Some(fs::metadata(path)?)
        } else {
            None
        };
        let regular = if let Some(before) = linked_target
            .as_ref()
            .or(entry.as_ref())
            .filter(|e| e.is_file())
        {
            // Confirm write access without truncating the archive or following a changed leaf.
            let resolved;
            let source = if follow {
                resolved = path.canonicalize()?;
                &resolved
            } else {
                path
            };
            let file = File::from(open(
                source,
                OFlags::WRONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK,
                Mode::empty(),
            )?);
            if !unchanged(before, &file.metadata()?) {
                return Err(changed());
            }
            Some(file)
        } else {
            None
        };
        Ok(Self {
            operation,
            entry,
            linked_target,
            regular,
        })
    }

    /// Atomically publish the finished archive with the destination’s access metadata.
    ///
    /// # Errors
    /// Returns an error when permissions, ownership, or a Linux access ACL cannot
    /// be applied, when the destination has changed, or when publication fails.
    pub fn publish(&self, staged: NamedTempFile, parent: &Path, path: &Path) -> io::Result<()> {
        // A zero-length creation probe lets the kernel apply the directory's default
        // ACL, set-group-ID policy and the caller's umask without exposing archive data.
        let template;
        let source = if let Some(file) = &self.regular {
            file
        } else {
            template = tempfile::Builder::new()
                .permissions(Permissions::from_mode(0o666))
                .tempfile_in(parent)?;
            if self.operation == ArchiveOperation::Update {
                template.reopen()?;
            }
            template.as_file()
        };
        let metadata = source.metadata()?;
        let output = staged.as_file();
        let current = output.metadata()?;
        if (current.uid(), current.gid()) != (metadata.uid(), metadata.gid()) {
            fchown(output, Some(metadata.uid()), Some(metadata.gid()))?;
        }
        #[cfg(target_os = "linux")]
        access_acl(source, output)?;
        let mask = match self.operation {
            ArchiveOperation::Create => 0o777,
            ArchiveOperation::Update => 0o7777,
        };
        output.set_permissions(Permissions::from_mode(metadata.mode() & mask))?;
        if self.operation == ArchiveOperation::Update && metadata.mode() & 0o6000 != 0 {
            // Let the filesystem clear set-ID bits for a content update under the caller’s credentials.
            let mut first_byte = [0];
            if output.read_at(&mut first_byte, 0)? != 0 {
                output.write_all_at(&first_byte, 0)?;
            }
        }
        if let Some(before) = &self.entry {
            if !unchanged(before, &fs::symlink_metadata(path)?) {
                return Err(changed());
            }
            if let Some(target) = &self.linked_target
                && !unchanged(target, &fs::metadata(path)?)
            {
                return Err(changed());
            }
            staged.persist(path)?;
        } else {
            staged.persist_noclobber(path)?;
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
fn access_acl(source: &File, output: &File) -> io::Result<()> {
    use xattr::FileExt;
    const ACCESS: &str = "system.posix_acl_access";
    let read = |file: &File| match file.get_xattr(ACCESS) {
        Err(error) if error.kind() == io::ErrorKind::Unsupported => Ok(None),
        result => result,
    };
    if let Some(acl) = read(source)? {
        output.set_xattr(ACCESS, &acl)?;
    } else if read(output)?.is_some() {
        output.remove_xattr(ACCESS)?;
    }
    Ok(())
}
