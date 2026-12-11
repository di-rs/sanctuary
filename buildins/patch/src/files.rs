use crate::unified::invalid;
use nix::{
    errno::Errno,
    fcntl::{AtFlags, OFlag, openat, renameat},
    sys::stat::{Mode, fstatat, mkdirat},
    unistd::{UnlinkatFlags, unlinkat},
};
use std::{
    ffi::{OsStr, OsString},
    fs::{File, Metadata, Permissions},
    io::{self, Read, Write},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Component, Path, PathBuf},
};

pub fn header_path(path: &Path, strip: Option<usize>) -> io::Result<PathBuf> {
    if path.is_absolute() || path.components().any(|c| c == Component::ParentDir) {
        return Err(invalid("unsafe path in unified diff"));
    }
    let parts: Vec<_> = path
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s),
            _ => None,
        })
        .collect();
    let n = strip.unwrap_or_else(|| parts.len().saturating_sub(1));
    let retained = parts
        .get(n..)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid("too few components for the requested strip count"))?;
    Ok(retained.iter().collect())
}

struct Location {
    dir: File,
    name: OsString,
}

fn locate(path: &Path, create_dirs: bool) -> io::Result<Location> {
    let mut dir = File::open(if path.is_absolute() { "/" } else { "." })?;
    let mut parts = path
        .components()
        .filter(|c| !matches!(c, Component::CurDir | Component::RootDir))
        .peekable();
    while let Some(part) = parts.next() {
        let Component::Normal(s) = part else {
            return Err(invalid("parent traversal is not allowed"));
        };
        if parts.peek().is_none() {
            return Ok(Location {
                dir,
                name: s.to_owned(),
            });
        }
        let flags = OFlag::O_RDONLY | OFlag::O_CLOEXEC | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW;
        let child = match openat(&dir, s, flags, Mode::empty()) {
            Err(Errno::ENOENT) if create_dirs => {
                match mkdirat(&dir, s, Mode::from_bits_truncate(0o777)) {
                    Ok(()) | Err(Errno::EEXIST) => {}
                    Err(e) => return Err(e.into()),
                }
                openat(&dir, s, flags, Mode::empty())?
            }
            result => result?,
        };
        dir = File::from(child);
    }
    Err(invalid("missing target filename"))
}

pub struct Original {
    pub bytes: Vec<u8>,
    meta: Metadata,
}

impl Location {
    fn open_file(&self) -> io::Result<File> {
        let flags = OFlag::O_RDONLY | OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK | OFlag::O_CLOEXEC;
        Ok(File::from(openat(
            &self.dir,
            self.name.as_os_str(),
            flags,
            Mode::empty(),
        )?))
    }
}

pub fn read(path: &Path) -> io::Result<Option<Original>> {
    let mut file = match locate(path, false).and_then(|location| location.open_file()) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        result => result?,
    };
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(invalid("target is not a regular file"));
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(Some(Original { bytes, meta }))
}

fn same_file(item: &Location, original: Option<&Original>) -> io::Result<()> {
    match fstatat(
        &item.dir,
        item.name.as_os_str(),
        AtFlags::AT_SYMLINK_NOFOLLOW,
    ) {
        Ok(stat)
            if original.is_some_and(|o| {
                o.meta.ino() == stat.st_ino && i128::from(stat.st_dev) == i128::from(o.meta.dev())
            }) =>
        {
            Ok(())
        }
        Err(Errno::ENOENT) if original.is_none() => Ok(()),
        _ => Err(io::Error::other("target changed during patching")),
    }
}

pub fn publish(
    path: &Path,
    data: Option<&[u8]>,
    original: Option<&Original>,
    mask: u32,
) -> io::Result<()> {
    let item = locate(path, data.is_some())?;
    same_file(&item, original)?;
    let Some(bytes) = data else {
        unlinkat(&item.dir, item.name.as_os_str(), UnlinkatFlags::NoRemoveDir)?;
        return Ok(());
    };
    let random = getrandom::u64().map_err(io::Error::other)?;
    let name = format!(".patch-{random:016x}");
    let tmp = OsStr::new(&name);
    let flags =
        OFlag::O_WRONLY | OFlag::O_CREAT | OFlag::O_EXCL | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC;
    let mut file = File::from(openat(
        &item.dir,
        tmp,
        flags,
        Mode::S_IRUSR | Mode::S_IWUSR,
    )?);
    let result = (|| -> io::Result<()> {
        file.write_all(bytes)?;
        if let Some(original) = original {
            let source = item.open_file()?;
            if !cli_mode::file_access::same_snapshot(&original.meta, &source.metadata()?) {
                return Err(io::Error::other("target changed during patching"));
            }
            cli_mode::file_access::copy(
                &source,
                &file,
                Permissions::from_mode(original.meta.mode() & 0o777),
            )?;
            if !cli_mode::file_access::same_snapshot(&original.meta, &source.metadata()?) {
                return Err(io::Error::other("target changed during patching"));
            }
        } else {
            file.set_permissions(Permissions::from_mode(0o666 & !mask))?;
        }
        same_file(&item, original)?;
        renameat(&item.dir, tmp, &item.dir, item.name.as_os_str())?;
        Ok(())
    })();
    if result.is_err() {
        let _ = unlinkat(&item.dir, tmp, UnlinkatFlags::NoRemoveDir);
    }
    result
}
