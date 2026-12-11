use clap::Parser;
use cli_mode::{ModeSpec, process_mask, unix_mode};
use cli_schema::Schema;
use nix::{
    dir::Dir,
    errno::Errno,
    fcntl::{AT_FDCWD, AtFlags, OFlag, openat},
    libc::{dev_t, ino_t},
    sys::stat::{FchmodatFlags, FileStat, Mode, SFlag, fchmod, fchmodat, fstat, fstatat, stat},
};
use std::{
    collections::HashSet,
    ffi::OsStr,
    fs::File,
    io,
    os::{
        fd::{AsFd, BorrowedFd},
        unix::ffi::OsStrExt,
    },
    path::{Path, PathBuf},
    process::ExitCode,
    rc::Rc,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'R',
        long,
        help = "Apply modes recursively without following nested symlinks"
    )]
    recursive: bool,
    #[arg(short = 'f', long, help = "Suppress diagnostics")]
    silent: bool,
    #[arg(
        value_name = "MODE",
        allow_hyphen_values = true,
        help = "Octal or symbolic permission specification"
    )]
    mode: ModeSpec,
    #[arg(required = true, value_name = "FILE", help = "Paths to update")]
    files: Vec<PathBuf>,
}

type Identity = (dev_t, ino_t);

struct Directory {
    file: File,
    path: PathBuf,
}

struct Entry {
    name: PathBuf,
    parent: Option<Rc<Directory>>,
}

impl Entry {
    fn lookup(&self) -> (BorrowedFd<'_>, &Path) {
        let parent = self
            .parent
            .as_ref()
            .map_or(AT_FDCWD, |dir| dir.file.as_fd());
        (parent, &self.name)
    }

    fn display_path(&self) -> PathBuf {
        self.parent
            .as_ref()
            .map_or_else(|| self.name.clone(), |dir| dir.path.join(&self.name))
    }

    fn chmod(&self, mode: u32) -> io::Result<()> {
        let (parent, name) = self.lookup();
        let follow = if self.parent.is_none() {
            FchmodatFlags::FollowSymlink
        } else {
            FchmodatFlags::NoFollowSymlink
        };
        Ok(fchmodat(parent, name, unix_mode(mode)?, follow)?)
    }

    fn open_directory(&self) -> nix::Result<File> {
        let (parent, name) = self.lookup();
        let mut flags = OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_CLOEXEC;
        if self.parent.is_some() {
            flags |= OFlag::O_NOFOLLOW;
        }
        Ok(File::from(openat(parent, name, flags, Mode::empty())?))
    }
}

enum Task {
    Visit(Entry),
    Finish {
        directory: Rc<Directory>,
        mode: Mode,
    },
}

const fn identity(metadata: &FileStat) -> Identity {
    (metadata.st_dev, metadata.st_ino)
}

impl Args {
    fn visit(
        &self,
        entry: &Entry,
        mask: u32,
        root: Identity,
        visited: &mut HashSet<Identity>,
        stack: &mut Vec<Task>,
    ) -> io::Result<()> {
        let (parent, name) = entry.lookup();
        let flags = if entry.parent.is_some() {
            AtFlags::AT_SYMLINK_NOFOLLOW
        } else {
            AtFlags::empty()
        };
        let metadata = fstatat(parent, name, flags)?;
        let kind = SFlag::from_bits_truncate(metadata.st_mode) & SFlag::S_IFMT;
        if kind == SFlag::S_IFLNK {
            return Ok(());
        }
        let is_dir = kind == SFlag::S_IFDIR;
        #[allow(
            clippy::useless_conversion,
            reason = "mode_t is u16 on macOS and u32 on Linux"
        )]
        let old = u32::from(metadata.st_mode) & 0o7777;
        let mode = self.mode.apply(old, mask, is_dir);
        if !(self.recursive && is_dir) {
            return entry.chmod(mode);
        }
        if identity(&metadata) == root {
            return Err(io::Error::other(
                "refusing recursive change to filesystem root",
            ));
        }
        if !visited.insert(identity(&metadata)) {
            return Ok(());
        }
        let interim = old | mode;
        let directory = match entry.open_directory() {
            Err(Errno::EACCES) => {
                if interim != old {
                    entry.chmod(interim)?;
                }
                match entry.open_directory() {
                    Ok(file) => file,
                    Err(error) => {
                        entry.chmod(mode)?;
                        return Err(error.into());
                    }
                }
            }
            result => result?,
        };
        if identity(&fstat(&directory)?) != identity(&metadata) {
            return Err(io::Error::other("directory changed during traversal"));
        }
        if interim != old {
            fchmod(&directory, unix_mode(interim)?)?;
        }
        let directory = Rc::new(Directory {
            file: directory,
            path: entry.display_path(),
        });
        stack.push(Task::Finish {
            directory: Rc::clone(&directory),
            mode: unix_mode(mode)?,
        });
        let mut entries = Dir::from_fd(directory.file.try_clone()?.into())?;
        for entry_name in entries.iter() {
            let item = entry_name?;
            let bytes = item.file_name().to_bytes();
            if bytes != b"." && bytes != b".." {
                stack.push(Task::Visit(Entry {
                    name: PathBuf::from(OsStr::from_bytes(bytes)),
                    parent: Some(Rc::clone(&directory)),
                }));
            }
        }
        Ok(())
    }

    fn execute(&self) -> io::Result<ExitCode> {
        let mask = process_mask();
        let root = identity(&stat("/")?);
        let mut status = ExitCode::SUCCESS;
        for path in &self.files {
            let mut visited = HashSet::new();
            let mut stack = vec![Task::Visit(Entry {
                name: path.clone(),
                parent: None,
            })];
            while let Some(task) = stack.pop() {
                let (path, result) = match task {
                    Task::Visit(entry) => {
                        let result = self.visit(&entry, mask, root, &mut visited, &mut stack);
                        (entry.display_path(), result)
                    }
                    Task::Finish { directory, mode } => (
                        directory.path.clone(),
                        fchmod(&directory.file, mode).map_err(io::Error::from),
                    ),
                };
                if let Err(error) = result {
                    if !self.silent {
                        eprintln!("chmod: {}: {error}", path.display());
                    }
                    status = ExitCode::FAILURE;
                }
            }
        }
        Ok(status)
    }
}

fn main() -> ExitCode {
    Args::run(|| match Args::parse().execute() {
        Ok(status) => status,
        Err(error) => {
            eprintln!("chmod: {error}");
            ExitCode::FAILURE
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn child_directory_uses_its_parent_handle() -> Result<(), Box<dyn std::error::Error>> {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
        let entry = Entry {
            parent: Some(Rc::new(Directory {
                file: File::open(&fixtures)?,
                path: PathBuf::from("display-only"),
            })),
            name: PathBuf::from("inputs"),
        };
        let expected = stat(&fixtures.join("inputs"))?;
        if identity(&fstat(entry.open_directory()?)?) != identity(&expected) {
            return Err("child directory did not open relative to its parent".into());
        }
        Ok(())
    }
}
