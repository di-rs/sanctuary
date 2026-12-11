use clap::Parser;
use cli_mode::ModeSpec;
use cli_schema::Schema;
use rustix::fs::OFlags;
use std::{
    fs::{self, File, FileTimes, Permissions},
    io,
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::ExitCode,
};
use tempfile::NamedTempFile;

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[command(flatten)]
    destination: Destination,
    #[arg(
        short = 'm',
        long,
        default_value = "755",
        value_name = "MODE",
        help = "Set octal or symbolic permissions"
    )]
    mode: ModeSpec,
    #[arg(
        short = 'p',
        long,
        help = "Preserve source access and modification times"
    )]
    preserve_timestamps: bool,
    #[arg(short = 'c', help = "Accept the historical copy flag")]
    copy: bool,
    #[arg(required = true, value_name = "PATH")]
    paths: Vec<PathBuf>,
}

#[derive(clap::Args)]
struct Destination {
    #[arg(short = 'd', long, conflicts_with_all = ["target_directory", "no_target_directory", "parents"], help = "Create the named directories")]
    directory: bool,
    #[arg(short = 'D', help = "Create missing destination parents")]
    parents: bool,
    #[arg(
        short = 't',
        long,
        value_name = "DIR",
        conflicts_with = "no_target_directory",
        help = "Copy each source into DIR"
    )]
    target_directory: Option<PathBuf>,
    #[arg(
        short = 'T',
        long,
        help = "Treat the final operand as an exact destination path"
    )]
    no_target_directory: bool,
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

fn directory(path: &Path, mode: u32, update: bool) -> io::Result<()> {
    let ancestor = parent(path);
    if !ancestor.is_dir() && ancestor != path {
        directory(ancestor, 0o755, false)?;
    }
    match fs::create_dir(path) {
        Ok(()) => (),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists && path.is_dir() => {
            if !update {
                return Ok(());
            }
        }
        Err(e) => return Err(e),
    }
    fs::set_permissions(path, Permissions::from_mode(mode))
}

fn copy(source: &Path, dest: &Path, args: &Args) -> io::Result<()> {
    let flags = i32::try_from(OFlags::NONBLOCK.bits()).map_err(io::Error::other)?;
    let mut input = File::options()
        .read(true)
        .custom_flags(flags)
        .open(source)?;
    let metadata = input.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::other("expected a regular source file"));
    }
    if let Ok(other) = fs::metadata(dest) {
        if (metadata.dev(), metadata.ino()) == (other.dev(), other.ino()) {
            return Err(io::Error::other("source and destination are the same file"));
        }
        if other.is_dir() {
            return Err(io::Error::other("cannot replace a directory"));
        }
    }
    if args.destination.parents {
        directory(parent(dest), 0o755, false)?;
    }
    let mut staged = NamedTempFile::new_in(parent(dest))?;
    io::copy(&mut input, staged.as_file_mut())?;
    staged
        .as_file()
        .set_permissions(Permissions::from_mode(args.mode.apply(0, 0, false)))?;
    if args.preserve_timestamps {
        let times = FileTimes::new()
            .set_accessed(metadata.accessed()?)
            .set_modified(metadata.modified()?);
        staged.as_file().set_times(times)?;
    }
    staged.persist(dest).map_err(|e| e.error)?;
    Ok(())
}

fn run(args: &Args) -> io::Result<ExitCode> {
    let mut status = ExitCode::SUCCESS;
    let mut report = |path: &Path, result: io::Result<()>| {
        if let Err(e) = result {
            eprintln!("install: {}: {e}", path.display());
            status = ExitCode::FAILURE;
        }
    };
    if args.destination.directory {
        for path in &args.paths {
            report(path, directory(path, args.mode.apply(0, 0, true), true));
        }
        return Ok(status);
    }
    let (target, sources) = match &args.destination.target_directory {
        Some(target) => {
            if args.destination.parents {
                directory(target, 0o755, false)?;
            }
            if !target.is_dir() {
                return Err(io::Error::other("target is not a directory"));
            }
            (target, args.paths.as_slice())
        }
        None => args
            .paths
            .split_last()
            .ok_or_else(|| io::Error::other("missing destination"))?,
    };
    let to_dir = !args.destination.no_target_directory && target.is_dir();
    if sources.is_empty() || (!to_dir && sources.len() != 1) {
        return Err(io::Error::other(
            "expected a source and destination, or multiple sources and a directory",
        ));
    }
    for source in sources {
        if to_dir {
            if let Some(name) = source.file_name() {
                report(source, copy(source, &target.join(name), args));
            } else {
                report(source, Err(io::Error::other("source needs a file name")));
            }
        } else {
            report(source, copy(source, target, args));
        }
    }
    Ok(status)
}

fn main() -> ExitCode {
    Args::run(|| {
        run(&Args::parse()).unwrap_or_else(|error| {
            eprintln!("install: {error}");
            ExitCode::FAILURE
        })
    })
}
