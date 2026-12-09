use clap::Parser;
use cli_schema::Schema;
use rustix::fs::{CWD, RenameFlags, renameat_with};
use std::{
    ffi::{OsStr, OsString},
    fs, io,
    os::unix::ffi::OsStrExt,
    os::unix::fs::MetadataExt,
    path::Path,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'n',
        long,
        overrides_with = "force",
        help = "Skip existing destinations"
    )]
    no_clobber: bool,
    #[arg(
        short = 'f',
        long,
        overrides_with = "no_clobber",
        help = "Replace the destination without prompting"
    )]
    force: bool,
    #[arg(short = 'T', long, help = "Treat the last operand as a file name")]
    no_target_directory: bool,
    #[arg(required = true, num_args = 2.., value_name = "PATH")]
    paths: Vec<OsString>,
}

fn move_path(source: &Path, dest: &Path, skip: bool) -> io::Result<()> {
    if skip {
        if fs::symlink_metadata(dest).is_ok() {
            return Ok(());
        }
        match renameat_with(CWD, source, CWD, dest, RenameFlags::NOREPLACE) {
            Err(rustix::io::Errno::EXIST) => return Ok(()),
            result => return result.map_err(io::Error::from),
        }
    }
    let from = fs::symlink_metadata(source)?;
    if let Ok(to) = fs::symlink_metadata(dest)
        && ((from.dev(), from.ino()) == (to.dev(), to.ino())
            || (from.is_symlink()
                && !to.is_symlink()
                && fs::canonicalize(source)
                    .is_ok_and(|p| fs::canonicalize(dest).is_ok_and(|d| p == d))))
    {
        return Err(io::Error::other(
            "source and destination identify the same file",
        ));
    }
    fs::rename(source, dest)
}

fn main() -> ExitCode {
    Args::run(|| {
        let args = Args::parse();
        let Some((dest, sources)) = args.paths.split_last() else {
            return ExitCode::FAILURE;
        };
        let dest = Path::new(dest);
        let to_directory = !args.no_target_directory && dest.is_dir();
        if sources.len() > 1 && !to_directory {
            eprintln!("mv: multiple sources require a destination directory");
            return ExitCode::FAILURE;
        }
        let mut status = ExitCode::SUCCESS;
        let mut written = std::collections::HashSet::new();
        for name in sources {
            let source = Path::new(name);
            let Some(basename) = name
                .as_encoded_bytes()
                .rsplit(|&b| b == b'/')
                .find(|s| !s.is_empty())
            else {
                eprintln!("mv: {}: operand has no file name", source.display());
                status = ExitCode::FAILURE;
                continue;
            };
            let output = if to_directory {
                dest.join(OsStr::from_bytes(basename))
            } else {
                dest.to_owned()
            };
            if written.contains(&output) {
                eprintln!(
                    "mv: refusing to overwrite an earlier operand at {}",
                    output.display()
                );
                status = ExitCode::FAILURE;
                continue;
            }
            if let Err(error) = move_path(source, &output, args.no_clobber) {
                eprintln!("mv: {} -> {}: {error}", source.display(), output.display());
                status = ExitCode::FAILURE;
            } else if sources.len() > 1 && !args.no_clobber {
                written.insert(output);
            }
        }
        status
    })
}
