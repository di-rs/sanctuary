use clap::Parser;
use cli_schema::Schema;
use nix::{
    dir::Dir,
    errno::Errno,
    fcntl::{AT_FDCWD, AtFlags, OFlag},
    sys::stat::{FileStat, Mode, SFlag, fstat, fstatat, stat},
    unistd::{AccessFlags, UnlinkatFlags, faccessat, unlinkat},
};
use std::{
    ffi::OsStr,
    io::{self, IsTerminal, Write},
    os::unix::{
        ffi::OsStrExt,
        io::{AsFd, BorrowedFd},
    },
    path::{Path, PathBuf},
    process::ExitCode,
    rc::Rc,
};

#[derive(Parser, Schema)]
#[command(version, about)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each option exposes an independent rm command-line switch"
)]
struct Args {
    #[arg(
        short = 'r',
        visible_short_alias = 'R',
        long,
        help = "Remove directory contents recursively"
    )]
    recursive: bool,
    #[arg(short = 'd', long, help = "Remove empty directories")]
    dir: bool,
    #[arg(short='f',long,overrides_with_all=["interactive","once"],help="Skip prompts and ignore missing paths")]
    force: bool,
    #[arg(short='i',overrides_with_all=["force","once"],help="Prompt before each removal")]
    interactive: bool,
    #[arg(short='I',overrides_with_all=["force","interactive"],help="Prompt once for recursive removal or more than three operands")]
    once: bool,
    #[arg(short = 'v', long, help = "Report each removed path")]
    verbose: bool,
    #[arg(value_name = "FILE", help = "Paths to remove")]
    files: Vec<PathBuf>,
}

#[derive(Clone)]
enum Parent {
    Cwd,
    Directory(Rc<Dir>),
}
impl Parent {
    fn fd(&self) -> BorrowedFd<'_> {
        match self {
            Self::Cwd => AT_FDCWD,
            Self::Directory(dir) => dir.as_fd(),
        }
    }
}

struct Entry {
    parent: Parent,
    name: PathBuf,
    path: PathBuf,
    must_be_dir: bool,
}
enum Task {
    Visit(Entry),
    Finish(Entry, Box<FileStat>),
}

fn original(path: &Path) -> io::Result<Entry> {
    let raw = path.as_os_str().as_bytes();
    let trim = raw
        .iter()
        .rposition(|b| *b != b'/')
        .map_or(0, |i| i.saturating_add(1));
    let (text, _) = raw.split_at(trim);
    let last = text.rsplit(|b| *b == b'/').next().unwrap_or_default();
    if matches!(last, b"." | b"..") {
        return Err(io::Error::other("refusing to remove . or .."));
    }
    if text.is_empty() && !raw.is_empty() {
        return Err(io::Error::other("refusing to remove the filesystem root"));
    }
    Ok(Entry {
        parent: Parent::Cwd,
        name: OsStr::from_bytes(text).into(),
        path: path.to_owned(),
        must_be_dir: trim != raw.len(),
    })
}

const fn same(a: &FileStat, b: &FileStat) -> bool {
    a.st_dev == b.st_dev && a.st_ino == b.st_ino
}
fn info(entry: &Entry) -> nix::Result<FileStat> {
    fstatat(entry.parent.fd(), &entry.name, AtFlags::AT_SYMLINK_NOFOLLOW)
}

fn ask(question: &str) -> io::Result<bool> {
    let mut error = io::stderr().lock();
    write!(error, "rm: {question} ")?;
    error.flush()?;
    drop(error);
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    Ok(answer.trim_start().starts_with(['y', 'Y']))
}

impl Args {
    fn confirm(&self, e: &Entry, directory: bool) -> io::Result<bool> {
        let tty_check = !self.force && !self.once && io::stdin().is_terminal();
        let protected = tty_check
            && matches!(
                faccessat(
                    e.parent.fd(),
                    &e.name,
                    AccessFlags::W_OK,
                    AtFlags::AT_EACCESS
                ),
                Err(Errno::EACCES | Errno::EROFS)
            );
        if self.interactive || protected {
            let action = if directory { "descend into" } else { "remove" };
            ask(&format!("{action} '{}'?", e.path.display()))
        } else {
            Ok(true)
        }
    }

    fn unlink(&self, e: &Entry, directory: bool) -> io::Result<()> {
        unlinkat(
            e.parent.fd(),
            &e.name,
            if directory {
                UnlinkatFlags::RemoveDir
            } else {
                UnlinkatFlags::NoRemoveDir
            },
        )?;
        if self.verbose {
            let kind = if directory {
                "removed directory"
            } else {
                "removed"
            };
            println!("{kind} '{}'", e.path.display());
        }
        Ok(())
    }

    fn visit(&self, entry: Entry, root: &FileStat, stack: &mut Vec<Task>) -> io::Result<()> {
        let meta = info(&entry)?;
        let directory = meta.st_mode & SFlag::S_IFMT.bits() == SFlag::S_IFDIR.bits();
        if !directory && entry.must_be_dir {
            return Err(io::Error::from(Errno::ENOTDIR));
        }
        if directory && same(&meta, root) {
            return Err(io::Error::other("refusing to remove the filesystem root"));
        }
        if directory && !self.recursive && !self.dir {
            return Err(io::Error::from(Errno::EISDIR));
        }
        if !self.confirm(&entry, directory && self.recursive)? {
            return Ok(());
        }
        if !directory || !self.recursive {
            return self.unlink(&entry, directory);
        }
        let mut dir = Dir::openat(
            entry.parent.fd(),
            &entry.name,
            OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC,
            Mode::empty(),
        )?;
        let opened = fstat(&dir)?;
        if !same(&meta, &opened) || same(&opened, root) {
            return Err(io::Error::other("directory changed during traversal"));
        }
        let mut names = Vec::new();
        for member in dir.iter() {
            let member = member?;
            let bytes = member.file_name().to_bytes();
            if !matches!(bytes, b"." | b"..") {
                names.push(PathBuf::from(OsStr::from_bytes(bytes)));
            }
        }
        let parent = Parent::Directory(Rc::new(dir));
        let base = entry.path.clone();
        stack.push(Task::Finish(entry, Box::new(opened)));
        for name in names.into_iter().rev() {
            stack.push(Task::Visit(Entry {
                path: base.join(&name),
                parent: parent.clone(),
                name,
                must_be_dir: false,
            }));
        }
        Ok(())
    }

    fn remove(&self) -> io::Result<ExitCode> {
        if self.files.is_empty() {
            return if self.force {
                Ok(ExitCode::SUCCESS)
            } else {
                Err(io::Error::other("missing operand"))
            };
        }
        if self.once
            && (self.recursive || self.files.len() > 3)
            && !ask("remove the requested paths?")?
        {
            return Ok(ExitCode::SUCCESS);
        }
        let root = stat("/")?;
        let mut success = true;
        for path in &self.files {
            let entry = match original(path) {
                Ok(entry) => entry,
                Err(error) => {
                    eprintln!("rm: {}: {error}", path.display());
                    success = false;
                    continue;
                }
            };
            let mut tasks = vec![Task::Visit(entry)];
            while let Some(task) = tasks.pop() {
                let (path, result) = match task {
                    Task::Visit(entry) => {
                        let path = entry.path.clone();
                        (path, self.visit(entry, &root, &mut tasks))
                    }
                    Task::Finish(entry, opened) => {
                        let result = (|| -> io::Result<()> {
                            if !same(&info(&entry)?, &opened) {
                                return Err(io::Error::other("directory changed before removal"));
                            }
                            if !self.interactive
                                || ask(&format!("remove directory '{}'?", entry.path.display()))?
                            {
                                self.unlink(&entry, true)?;
                            }
                            Ok(())
                        })();
                        (entry.path, result)
                    }
                };
                if let Err(error) = result
                    && !(self.force && error.kind() == io::ErrorKind::NotFound)
                {
                    eprintln!("rm: {}: {error}", path.display());
                    success = false;
                }
            }
        }
        Ok(if success {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        })
    }
}

fn main() -> ExitCode {
    Args::run(|| match Args::parse().remove() {
        Ok(status) => status,
        Err(error) => {
            eprintln!("rm: {error}");
            ExitCode::FAILURE
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recursive_guard_compares_directory_identity_before_descending()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = std::env::temp_dir().join(format!("sanctuary-rm-test-{}", std::process::id()));
        let dir = cli_testing::TestContext::new("/bin/false", &root).workspace()?;
        let data = dir.path().join("preserved");
        std::fs::write(&data, b"keep")?;
        let args = Args::try_parse_from(["rm", "-rf", "safe-operand"])?;
        let result = args.visit(original(dir.path())?, &stat(dir.path())?, &mut Vec::new());
        if result.is_ok() || std::fs::read(data)? != b"keep" {
            return Err("recursive guard failed to preserve the protected identity".into());
        }
        Ok(())
    }
}
