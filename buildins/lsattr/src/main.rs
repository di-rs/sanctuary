use clap::Parser;
use cli_fileattrs::flags;
use cli_schema::Schema;
use std::{
    ffi::OsStr,
    fs,
    io::{self, Write},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short = 'd', help = "Inspect directories themselves")]
    directory: bool,
    #[arg(short = 'a', help = "Include hidden directory entries")]
    all: bool,
    #[arg(default_value = ".", help = "Files and directories to inspect")]
    paths: Vec<PathBuf>,
}

fn line(path: &Path, out: &mut impl Write) -> io::Result<()> {
    let flags = flags::read(path)?;
    write!(out, "{} ", flags::display(flags))?;
    out.write_all(path.as_os_str().as_bytes())?;
    out.write_all(b"\n")
}
fn report(args: &Args, path: &Path, out: &mut impl Write) -> io::Result<()> {
    if args.directory || !fs::symlink_metadata(path)?.is_dir() {
        return line(path, out);
    }
    if args.all {
        line(&path.join(OsStr::new(".")), out)?;
        line(&path.join(OsStr::new("..")), out)?;
    }
    let mut result = Ok(());
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        if (args.all || !entry.file_name().as_bytes().starts_with(b"."))
            && let Err(e) = line(&entry.path(), out)
        {
            eprintln!("lsattr: {}: {e}", entry.path().display());
            result = Err(io::Error::other("some entries could not be inspected"));
        }
    }
    result
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let mut out = io::stdout().lock();
        let mut status = ExitCode::SUCCESS;
        for path in &args.paths {
            if let Err(e) = report(&args, path, &mut out) {
                eprintln!("lsattr: {}: {e}", path.display());
                status = ExitCode::FAILURE;
            }
        }
        Ok(status)
    })
}
