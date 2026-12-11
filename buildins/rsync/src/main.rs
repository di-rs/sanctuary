use clap::Parser;
use cli_schema::Schema;
use filetime::FileTime;
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use rustix::{
    fs::{Mode, OFlags},
    process::umask,
};
use std::{
    ffi::OsStr,
    fs::{self, File, Metadata, Permissions},
    io,
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt, symlink},
    },
    path::{Path, PathBuf},
    process::ExitCode,
};
use tempfile::Builder;

#[derive(Parser, Schema)]
#[command(version, about)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent command-line flags"
)]
struct Args {
    #[arg(short = 'r', long, help = "Visit source directories recursively")]
    recursive: bool,
    #[arg(short = 'l', long, help = "Preserve symbolic links as links")]
    links: bool,
    #[arg(short = 't', long, help = "Preserve modification times")]
    times: bool,
    #[arg(short = 'p', long, help = "Preserve permission bits")]
    perms: bool,
    #[arg(short = 'n', long, help = "Check the transfer without writing")]
    dry_run: bool,
    #[arg(
        short = 'u',
        long,
        help = "Skip destination files newer than their source"
    )]
    update: bool,
    #[arg(
        short = 'I',
        long,
        help = "Copy regular files even if size and time match"
    )]
    ignore_times: bool,
    #[arg(long, help = "Skip existing destination entries")]
    ignore_existing: bool,
    #[arg(long, help = "Use file size alone for the quick check")]
    size_only: bool,
    #[arg(
        long = "exclude",
        value_name = "PATTERN",
        help = "Exclude matching names or relative paths"
    )]
    exclude: Vec<String>,
    #[arg(
        value_name = "SOURCE",
        help = "Local input; a trailing slash copies directory contents"
    )]
    source: PathBuf,
    #[arg(value_name = "DEST", help = "Local destination")]
    dest: PathBuf,
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}
fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}
fn entry(path: &Path) -> io::Result<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(m) => Ok(Some(m)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn local(path: &Path) -> bool {
    !path
        .as_os_str()
        .as_bytes()
        .split(|b| *b == b'/')
        .next()
        .is_some_and(|p| p.contains(&b':'))
}

struct Exclusions {
    names: GlobSet,
    paths: GlobSet,
}

impl Exclusions {
    fn compile<'a>(patterns: impl Iterator<Item = &'a String>) -> io::Result<Self> {
        let mut paths = GlobSetBuilder::new();
        let mut names = GlobSetBuilder::new();
        for pattern in patterns {
            let rule = pattern.trim_end_matches('/');
            let pattern = if !rule.starts_with('/') && rule.contains('/') {
                format!("**/{rule}")
            } else {
                rule.trim_start_matches('/').to_owned()
            };
            let glob = GlobBuilder::new(&pattern)
                .literal_separator(true)
                .build()
                .map_err(io::Error::other)?;
            if rule.contains('/') {
                paths.add(glob);
            } else {
                names.add(glob);
            }
        }
        Ok(Self {
            paths: paths.build().map_err(io::Error::other)?,
            names: names.build().map_err(io::Error::other)?,
        })
    }

    fn matches(&self, path: &Path) -> bool {
        self.paths.is_match(path)
            || path
                .file_name()
                .is_some_and(|name| self.names.is_match(name))
    }
}

struct Transfer<'a> {
    opts: &'a Args,
    exclude: Exclusions,
    exclude_dirs: Exclusions,
}

impl<'a> Transfer<'a> {
    fn new(opts: &'a Args) -> io::Result<Self> {
        Ok(Self {
            opts,
            exclude: Exclusions::compile(opts.exclude.iter().filter(|s| !s.ends_with('/')))?,
            exclude_dirs: Exclusions::compile(opts.exclude.iter().filter(|s| s.ends_with('/')))?,
        })
    }

    fn metadata(&self, file: &File, src: &Metadata) -> io::Result<()> {
        if self.opts.perms {
            file.set_permissions(Permissions::from_mode(src.mode() & 0o7777))?;
        }
        if self.opts.times {
            file.set_modified(src.modified()?)?;
        }
        Ok(())
    }

    fn file(
        &self,
        src: &Path,
        dest: &Path,
        info: &Metadata,
        old: Option<&Metadata>,
    ) -> io::Result<()> {
        if let Some(old) = old {
            if old.is_dir() {
                return Err(invalid("refusing to replace a directory with a file"));
            }
            if (old.ino(), old.dev()) == (info.ino(), info.dev()) {
                return Ok(());
            }
            if self.opts.ignore_existing
                || (self.opts.update && old.is_file() && old.mtime() > info.mtime())
            {
                return Ok(());
            }
            if old.is_file()
                && !self.opts.ignore_times
                && old.len() == info.len()
                && (self.opts.size_only || old.mtime() == info.mtime())
            {
                if !self.opts.dry_run && (self.opts.perms || self.opts.times) {
                    let flags = i32::try_from(OFlags::NOFOLLOW.bits()).map_err(io::Error::other)?;
                    let fd = File::options().read(true).custom_flags(flags).open(dest)?;
                    self.metadata(&fd, info)?;
                }
                return Ok(());
            }
        }
        if self.opts.dry_run {
            return Ok(());
        }
        let flags = i32::try_from((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits())
            .map_err(io::Error::other)?;
        let mut input = File::options().read(true).custom_flags(flags).open(src)?;
        let current = input.metadata()?;
        if !current.is_file() || (info.dev(), info.ino()) != (current.dev(), current.ino()) {
            return Err(invalid("source changed during transfer"));
        }
        let mode = old
            .filter(|m| m.is_file() && !self.opts.perms)
            .map_or_else(|| current.mode(), MetadataExt::mode)
            & 0o777;
        let mut temp = Builder::new()
            .permissions(Permissions::from_mode(mode))
            .tempfile_in(parent(dest))?;
        io::copy(&mut input, &mut temp)?;
        if let Some(existing) = old.filter(|m| m.is_file() && !self.opts.perms) {
            temp.as_file()
                .set_permissions(Permissions::from_mode(existing.mode() & 0o777))?;
        }
        self.metadata(temp.as_file(), &current)?;
        temp.persist(dest).map_err(|e| e.error)?;
        Ok(())
    }

    fn link(
        &self,
        src: &Path,
        dest: &Path,
        info: &Metadata,
        old: Option<&Metadata>,
    ) -> io::Result<()> {
        if self.opts.ignore_existing && old.is_some() {
            return Ok(());
        }
        if old.is_some_and(Metadata::is_dir) {
            return Err(invalid("refusing to replace a directory with a link"));
        }
        let text = fs::read_link(src)?;
        if self.opts.dry_run {
            return Ok(());
        }
        if !old.is_some_and(Metadata::is_symlink) || fs::read_link(dest)? != text {
            let stage = tempfile::tempdir_in(parent(dest))?;
            let staged = stage.path().join("link");
            symlink(text, &staged)?;
            fs::rename(staged, dest)?;
        }
        if self.opts.times {
            filetime::set_symlink_file_times(
                dest,
                FileTime::from_last_access_time(info),
                FileTime::from_last_modification_time(info),
            )?;
        }
        Ok(())
    }

    fn visit(&self, src: &Path, dest: &Path, relative: &Path) -> io::Result<()> {
        let info = fs::symlink_metadata(src)?;
        let old = entry(dest)?;
        if info.is_symlink() {
            if !self.opts.links {
                let shown = if relative.as_os_str().is_empty() {
                    src.file_name().map_or(src, Path::new)
                } else {
                    relative
                };
                println!("skipping non-regular file \"{}\"", shown.display());
                return Ok(());
            }
            return self.link(src, dest, &info, old.as_ref());
        }
        if info.is_file() {
            return self.file(src, dest, &info, old.as_ref());
        }
        if !info.is_dir() {
            return Err(invalid(
                "only regular files, directories and symbolic links are supported",
            ));
        }
        if !self.opts.recursive {
            return Err(invalid("a directory source requires --recursive"));
        }
        if old.as_ref().is_some_and(|existing| !existing.is_dir()) {
            return Err(invalid("destination directory is a file or symbolic link"));
        }
        if old.is_none() && !self.opts.dry_run {
            // Only this private mkdir runs with an empty mask. Even masks which
            // remove owner access must allow the receiver to populate its tree.
            let mask = umask(Mode::empty());
            let created = fs::DirBuilder::new().mode(0o700).create(dest);
            umask(mask);
            created?;
            #[cfg_attr(
                target_os = "linux",
                allow(
                    clippy::useless_conversion,
                    reason = "mode_t is u16 on macOS and u32 on Linux"
                )
            )]
            let mask = u32::from(mask.bits());
            let dir = File::from(rustix::fs::open(
                dest,
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW,
                Mode::empty(),
            )?);
            let mode = if self.opts.perms {
                info.mode() & 0o7777
            } else {
                (info.mode() & 0o777 & !mask) | (dir.metadata()?.mode() & 0o2000)
            };
            let children = self.children(src, dest, relative);
            dir.set_permissions(Permissions::from_mode(mode))?;
            children?;
            if self.opts.times {
                dir.set_modified(info.modified()?)?;
            }
        } else {
            self.children(src, dest, relative)?;
            if !self.opts.dry_run && (self.opts.perms || self.opts.times) {
                self.metadata(&File::open(dest)?, &info)?;
            }
        }
        Ok(())
    }

    fn excluded(&self, path: &Path, is_dir: bool) -> bool {
        self.exclude.matches(path) || is_dir && self.exclude_dirs.matches(path)
    }

    fn has_included_child(&self, src: &Path, relative: &Path) -> io::Result<bool> {
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            if !self.excluded(
                &relative.join(entry.file_name()),
                entry.file_type()?.is_dir(),
            ) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn children(&self, src: &Path, dest: &Path, relative: &Path) -> io::Result<()> {
        for child in fs::read_dir(src)? {
            let child = child?;
            let name = child.file_name();
            let path = relative.join(&name);
            if !self.excluded(&path, child.file_type()?.is_dir()) {
                self.visit(&child.path(), &dest.join(&name), &path)?;
            }
        }
        Ok(())
    }

    fn run(&self) -> io::Result<()> {
        let opts = self.opts;
        if !local(&opts.source) || !local(&opts.dest) {
            return Err(invalid("both operands must be local paths"));
        }
        let source = fs::symlink_metadata(&opts.source)?;
        let spelling = opts.source.as_os_str().as_bytes();
        let relative = opts
            .source
            .file_name()
            .filter(|_| !spelling.ends_with(b"/") && !spelling.ends_with(b"/."))
            .map_or_else(|| Path::new(""), Path::new);
        let named = !relative.as_os_str().is_empty();
        let dest_info = entry(&opts.dest)?;
        if dest_info.as_ref().is_some_and(Metadata::is_symlink)
            && fs::metadata(&opts.dest).is_ok_and(|m| m.is_dir())
        {
            return Err(invalid("destination directory must not be a symbolic link"));
        }
        if named && self.excluded(relative, source.is_dir()) {
            return Ok(());
        }
        let mut dest = if named && dest_info.as_ref().is_some_and(Metadata::is_dir) {
            opts.dest.join(relative)
        } else {
            opts.dest.clone()
        };
        if source.is_dir() {
            let source = opts.source.canonicalize()?;
            let candidate = if dest.is_dir() {
                dest.canonicalize()?
            } else {
                parent(&dest)
                    .canonicalize()?
                    .join(dest.file_name().unwrap_or_else(|| OsStr::new(".")))
            };
            if candidate.starts_with(source) {
                return Err(invalid("destination overlaps the source directory"));
            }
        }
        // A single retained entry can take the receiver's name. A named directory
        // with retained children needs a receiver directory for the transfer list.
        if named
            && dest_info.is_none()
            && (opts.dest.as_os_str().as_bytes().ends_with(b"/")
                || source.is_dir()
                    && opts.recursive
                    && self.has_included_child(&opts.source, relative)?)
        {
            if !opts.dry_run {
                fs::create_dir(&opts.dest)?;
            }
            dest = opts.dest.join(relative);
        }
        self.visit(&opts.source, &dest, relative)
    }
}

fn main() -> ExitCode {
    Args::run(|| {
        let args = Args::parse();
        match Transfer::new(&args).and_then(|transfer| transfer.run()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("rsync: {e}");
                ExitCode::from(23)
            }
        }
    })
}
