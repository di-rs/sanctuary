use clap::Parser;
use cli_mode::{ModeSpec, process_mask};
use cli_schema::Schema;
use nix::{
    fcntl::AT_FDCWD,
    sys::stat::{FchmodatFlags, Mode, fchmodat},
};
use std::{
    collections::HashSet,
    fs, io,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    process::ExitCode,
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

enum Task {
    Visit(PathBuf, bool),
    Finish(PathBuf, u32, bool),
}

fn change(path: &Path, mode: u32, explicit: bool) -> io::Result<()> {
    let bits = Mode::from_bits_truncate(mode.try_into().map_err(io::Error::other)?);
    fchmodat(
        AT_FDCWD,
        path,
        bits,
        if explicit {
            FchmodatFlags::FollowSymlink
        } else {
            FchmodatFlags::NoFollowSymlink
        },
    )
    .map_err(io::Error::from)
}

impl Args {
    fn visit(
        &self,
        path: PathBuf,
        mask: u32,
        explicit: bool,
        visited: &mut HashSet<(u64, u64)>,
        stack: &mut Vec<Task>,
    ) -> io::Result<()> {
        let meta = fs::symlink_metadata(&path)?;
        let metadata = if meta.is_symlink() {
            if !explicit {
                return Ok(());
            }
            fs::metadata(&path)?
        } else {
            meta
        };
        let is_dir = metadata.is_dir();
        let mode = self.mode.apply(metadata.permissions().mode(), mask, is_dir);
        if !(self.recursive && is_dir) {
            return change(&path, mode, explicit);
        }
        if path.canonicalize()? == Path::new("/") {
            return Err(io::Error::other(
                "refusing recursive change to filesystem root",
            ));
        }
        if !visited.insert((metadata.dev(), metadata.ino())) {
            return Ok(());
        }
        let old = metadata.permissions().mode() & 0o7777;
        let interim = old | mode;
        if interim != old {
            change(&path, interim, explicit)?;
        }
        let entries = fs::read_dir(&path);
        stack.push(Task::Finish(path, mode, explicit));
        for entry in entries? {
            stack.push(Task::Visit(entry?.path(), false));
        }
        Ok(())
    }
}

fn main() -> ExitCode {
    Args::run(|| {
        let args = Args::parse();
        let mask = process_mask();
        let mut stack: Vec<_> = args
            .files
            .iter()
            .rev()
            .map(|p| Task::Visit(p.clone(), true))
            .collect();
        let mut status = ExitCode::SUCCESS;
        let mut visited = HashSet::new();
        while let Some(task) = stack.pop() {
            let (path, result) = match task {
                Task::Visit(path, explicit) => {
                    if explicit {
                        visited.clear();
                    }
                    let result = args.visit(path.clone(), mask, explicit, &mut visited, &mut stack);
                    (path, result)
                }
                Task::Finish(path, mode, explicit) => {
                    let result = change(&path, mode, explicit);
                    (path, result)
                }
            };
            if let Err(error) = result {
                if !args.silent {
                    eprintln!("chmod: {}: {error}", path.display());
                }
                status = ExitCode::FAILURE;
            }
        }
        status
    })
}
