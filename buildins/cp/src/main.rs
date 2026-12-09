use clap::Parser;
use cli_schema::Schema;
use rustix::fs::OFlags;
use std::{
    ffi::{OsStr, OsString},
    fs::{self, File, Metadata, OpenOptions},
    io,
    os::unix::ffi::OsStrExt,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'R',
        short_alias = 'r',
        long,
        help = "Copy directory trees and preserve their symbolic links"
    )]
    recursive: bool,
    #[arg(short = 'n', long, help = "Skip existing destinations")]
    no_clobber: bool,
    #[arg(short = 'T', long, help = "Treat the last operand as a file name")]
    no_target_directory: bool,
    #[arg(required = true, num_args = 2.., value_name = "PATH")]
    paths: Vec<OsString>,
}

fn same(a: &Metadata, b: &Metadata) -> bool {
    (a.dev(), a.ino()) == (b.dev(), b.ino())
}

fn directory(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

fn copy_file(source: &Path, dest: &Path, skip: bool) -> io::Result<()> {
    let flags = i32::try_from(OFlags::NONBLOCK.bits()).map_err(io::Error::other)?;
    let mut input = File::options()
        .read(true)
        .custom_flags(flags)
        .open(source)?;
    let info = input.metadata()?;
    if !info.is_file() {
        return Err(io::Error::other("expected a regular source file"));
    }
    let mut output = match OpenOptions::new()
        .write(true)
        .mode(info.mode() & 0o777)
        .create_new(true)
        .open(dest)
    {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            let target = fs::metadata(dest)?;
            if target.is_dir() {
                return Err(io::Error::other("cannot overwrite a directory"));
            }
            if skip {
                return Ok(());
            }
            if !target.is_file() {
                return Err(io::Error::other("expected a regular destination file"));
            }
            let file = File::options().write(true).custom_flags(flags).open(dest)?;
            let target = file.metadata()?;
            if !target.is_file() || same(&info, &target) {
                return Err(io::Error::other(
                    "destination must be a different regular file",
                ));
            }
            file.set_len(0)?;
            file
        }
        Err(error) => return Err(error),
    };
    io::copy(&mut input, &mut output)?;
    Ok(())
}

fn copy_link(source: &Path, dest: &Path, skip: bool) -> io::Result<()> {
    let target = fs::read_link(source)?;
    match symlink(&target, dest) {
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
            if skip {
                return Ok(());
            }
            let to = fs::symlink_metadata(dest)?;
            if same(&fs::symlink_metadata(source)?, &to)
                || (!to.is_symlink() && fs::metadata(source).is_ok_and(|from| same(&from, &to)))
            {
                return Err(io::Error::other("source and destination are the same link"));
            }
            let staging = tempfile::tempdir_in(directory(dest))?;
            let entry = staging.path().join("link");
            symlink(target, &entry)?;
            fs::rename(entry, dest)
        }
        result => result,
    }
}

fn copy(source: &Path, dest: &Path, args: &Args) -> io::Result<()> {
    if !args.recursive {
        return copy_file(source, dest, args.no_clobber);
    }
    let mut modes = Vec::new();
    let result = copy_tree(source, dest, args.no_clobber, &mut modes);
    modes
        .into_iter()
        .rev()
        .fold(result, |result, (directory, mode)| {
            let restored = directory.set_permissions(fs::Permissions::from_mode(mode));
            result.and(restored)
        })
}

fn copy_tree(
    source: &Path,
    dest: &Path,
    skip: bool,
    modes: &mut Vec<(File, u32)>,
) -> io::Result<()> {
    if fs::symlink_metadata(source)?.is_dir() {
        let physical_source = fs::canonicalize(source)?;
        let physical_dest = if dest.exists() {
            fs::canonicalize(dest)?
        } else {
            fs::canonicalize(directory(dest))?.join(
                dest.file_name()
                    .ok_or_else(|| io::Error::other("missing destination name"))?,
            )
        };
        if physical_dest.starts_with(physical_source) {
            return Err(io::Error::other("cannot copy a directory into itself"));
        }
    }
    let mut pending = vec![(source.to_owned(), dest.to_owned())];
    let mut visited = std::collections::HashSet::new();
    let mut outcome = Ok(());
    while let Some((from, to)) = pending.pop() {
        if let Err(error) = copy_entry(&from, &to, skip, &mut pending, &mut visited, modes) {
            outcome = Err(io::Error::new(
                error.kind(),
                format!("{}: {error}", to.display()),
            ));
        }
    }
    outcome
}

fn copy_entry(
    from: &Path,
    to: &Path,
    skip: bool,
    pending: &mut Vec<(PathBuf, PathBuf)>,
    visited: &mut std::collections::HashSet<(u64, u64)>,
    modes: &mut Vec<(File, u32)>,
) -> io::Result<()> {
    let meta = fs::symlink_metadata(from)?;
    if meta.is_symlink() {
        return copy_link(from, to, skip);
    }
    if !meta.is_dir() {
        return copy_file(from, to, skip);
    }
    if !visited.insert((meta.dev(), meta.ino())) {
        return Err(io::Error::other(
            "directory appeared twice during traversal",
        ));
    }
    match fs::DirBuilder::new()
        .mode(meta.mode() & 0o777 | 0o700)
        .create(to)
    {
        Ok(()) => {
            let handle = File::open(to)?;
            let current = handle.metadata()?.mode() & 0o777;
            let final_mode = current & meta.mode();
            if current != final_mode {
                modes.push((handle, final_mode));
            }
        }
        Err(error)
            if error.kind() == io::ErrorKind::AlreadyExists
                && fs::symlink_metadata(to)?.is_dir() => {}
        Err(error) => return Err(error),
    }
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        pending.push((entry.path(), to.join(entry.file_name())));
    }
    Ok(())
}

fn run(args: &Args) -> io::Result<ExitCode> {
    let (dest, sources) = args
        .paths
        .split_last()
        .ok_or_else(|| io::Error::other("missing destination"))?;
    let dest = Path::new(dest);
    let to_directory = !args.no_target_directory && dest.is_dir();
    if sources.len() > 1 && !to_directory {
        return Err(io::Error::other(
            "multiple sources require a destination directory",
        ));
    }
    let mut status = ExitCode::SUCCESS;
    let mut written = std::collections::HashMap::new();
    for name in sources {
        let source = Path::new(name);
        let output = if to_directory {
            let base = name
                .as_encoded_bytes()
                .rsplit(|&b| b == b'/')
                .find(|s| !s.is_empty())
                .unwrap_or_default();
            dest.join(OsStr::from_bytes(base))
        } else {
            PathBuf::from(dest)
        };
        if let Some(previous) = written.get(&output) {
            if previous == &name {
                eprintln!(
                    "cp: warning: source file {} specified more than once",
                    source.display()
                );
            } else {
                eprintln!(
                    "cp: refusing to overwrite an earlier operand at {}",
                    output.display()
                );
                status = ExitCode::FAILURE;
            }
            continue;
        }
        if let Err(error) = copy(source, &output, args) {
            eprintln!("cp: {} -> {}: {error}", source.display(), output.display());
            status = ExitCode::FAILURE;
        } else if sources.len() > 1 && !args.no_clobber {
            written.insert(output, name);
        }
    }
    Ok(status)
}

fn main() -> ExitCode {
    Args::run(|| {
        run(&Args::parse()).unwrap_or_else(|error| {
            eprintln!("cp: {error}");
            ExitCode::FAILURE
        })
    })
}
