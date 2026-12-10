use clap::Parser;
use cli_schema::Schema;
use rustix::fs::{AtFlags, CWD, linkat};
use std::{
    fs, io,
    os::unix::fs::{MetadataExt, symlink},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short = 's', long, help = "Create a symbolic link")]
    symbolic: bool,
    #[arg(
        short = 'L',
        long,
        overrides_with = "physical",
        help = "Dereference symlink targets when hard linking"
    )]
    logical: bool,
    #[arg(
        short = 'P',
        long,
        overrides_with = "logical",
        help = "Hard link the target symlink itself"
    )]
    physical: bool,
    #[command(flatten)]
    destination: Destination,
    #[arg(required = true, value_name = "OPERAND")]
    operands: Vec<PathBuf>,
}

#[derive(clap::Args)]
struct Destination {
    #[arg(
        short = 'f',
        long,
        help = "Replace existing non-directory destinations"
    )]
    force: bool,
    #[arg(
        short = 'n',
        long,
        help = "Treat a destination symlink to a directory as a link"
    )]
    no_dereference: bool,
    #[arg(
        short = 't',
        long,
        value_name = "DIRECTORY",
        conflicts_with = "no_target_directory",
        help = "Place all links in DIRECTORY"
    )]
    target_directory: Option<PathBuf>,
    #[arg(
        short = 'T',
        long,
        help = "Always treat the second operand as the link name"
    )]
    no_target_directory: bool,
}

fn create(target: &Path, dest: &Path, args: &Args) -> io::Result<()> {
    if args.symbolic {
        return symlink(target, dest);
    }
    let follow = args.logical || (!args.physical && cfg!(target_os = "macos"));
    linkat(
        CWD,
        target,
        CWD,
        dest,
        if follow {
            AtFlags::SYMLINK_FOLLOW
        } else {
            AtFlags::empty()
        },
    )
    .map_err(Into::into)
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

fn link(target: &Path, dest: &Path, args: &Args) -> io::Result<()> {
    match create(target, dest, args) {
        Err(err) if args.destination.force && err.kind() == io::ErrorKind::AlreadyExists => {}
        result => return result,
    }
    if target.file_name() == dest.file_name() {
        let dir = fs::metadata(parent(dest))?;
        if fs::metadata(parent(target))
            .is_ok_and(|src| (src.dev(), src.ino()) == (dir.dev(), dir.ino()))
        {
            return Err(io::Error::other("target and link name are the same file"));
        }
    }
    let staging = tempfile::tempdir_in(parent(dest))?;
    let replacement = staging.path().join("link");
    create(target, &replacement, args)?;
    fs::rename(replacement, dest)
}

fn directory_links(targets: &[PathBuf], dir: &Path, args: &Args) -> io::Result<()> {
    if !fs::metadata(dir)?.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotADirectory,
            dir.display().to_string(),
        ));
    }
    let mut failed = false;
    for target in targets {
        let result = target
            .file_name()
            .ok_or_else(|| io::Error::other("missing link basename"))
            .and_then(|name| link(target, &dir.join(name), args));
        if let Err(error) = result {
            eprintln!("ln: {} in {}: {error}", target.display(), dir.display());
            failed = true;
        }
    }
    if failed {
        return Err(io::Error::other("one or more links could not be created"));
    }
    Ok(())
}

fn run(args: &Args) -> io::Result<()> {
    if let Some(dir) = &args.destination.target_directory {
        return directory_links(&args.operands, dir, args);
    }
    if args.destination.no_target_directory {
        let [target, dest] = args.operands.as_slice() else {
            return Err(io::Error::other("-T requires exactly two operands"));
        };
        return link(target, dest, args);
    }
    match args.operands.as_slice() {
        [target] => directory_links(std::slice::from_ref(target), Path::new("."), args),
        [target, dest]
            if !(if args.destination.no_dereference {
                fs::symlink_metadata(dest)
            } else {
                fs::metadata(dest)
            })
            .is_ok_and(|m| m.is_dir()) =>
        {
            link(target, dest, args)
        }
        operands => {
            let (dir, targets) = operands
                .split_last()
                .ok_or_else(|| io::Error::other("missing operand"))?;
            directory_links(targets, dir, args)
        }
    }
}

fn main() -> ExitCode {
    Args::run(|| match run(&Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ln: {error}");
            ExitCode::FAILURE
        }
    })
}
