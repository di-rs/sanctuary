use rustix::fs::{Mode, OFlags, open};
use std::{
    fs::{self, File, Metadata, Permissions},
    io,
    os::unix::fs::{MetadataExt, PermissionsExt, fchown},
    path::Path,
};
use tempfile::NamedTempFile;

pub struct Destination {
    entry: Option<Metadata>,
    regular: Option<File>,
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
    pub fn inspect(path: &Path) -> io::Result<Self> {
        let entry = match fs::symlink_metadata(path) {
            Ok(entry) => Some(entry),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let regular = if let Some(before) = entry.as_ref().filter(|e| e.is_file()) {
            // Confirm write access without truncating the archive or following a changed leaf.
            let file = File::from(open(
                path,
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
        Ok(Self { entry, regular })
    }

    pub fn publish(&self, staged: NamedTempFile, parent: &Path, path: &Path) -> io::Result<()> {
        // A zero-length creation probe lets the kernel apply the directory's default
        // ACL, set-group-ID policy and the caller's umask without exposing archive data.
        let template;
        let source = if let Some(file) = &self.regular {
            file
        } else {
            template = tempfile::Builder::new()
                .permissions(Permissions::from_mode(0o666))
                .tempfile_in(parent)?
                .into_file();
            &template
        };
        let metadata = source.metadata()?;
        let output = staged.as_file();
        let current = output.metadata()?;
        if (current.uid(), current.gid()) != (metadata.uid(), metadata.gid()) {
            fchown(output, Some(metadata.uid()), Some(metadata.gid()))?;
        }
        #[cfg(target_os = "linux")]
        access_acl(source, output)?;
        output.set_permissions(Permissions::from_mode(metadata.mode() & 0o777))?;
        if let Some(before) = &self.entry {
            if !unchanged(before, &fs::symlink_metadata(path)?) {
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
