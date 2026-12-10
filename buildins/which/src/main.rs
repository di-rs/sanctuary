use clap::Parser;
use cli_schema::Schema;
use rustix::fs::{Access, AtFlags, CWD, accessat};
use std::{
    env,
    ffi::OsStr,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short, long, help = "Print every matching executable in PATH order")]
    all: bool,
    #[arg(
        required = true,
        value_name = "COMMAND",
        help = "Executable name or path to locate"
    )]
    names: Vec<PathBuf>,
}

fn report(path: &Path, output: &mut impl Write) -> io::Result<bool> {
    if !path.is_file() || accessat(CWD, path, Access::EXEC_OK, AtFlags::EACCESS).is_err() {
        return Ok(false);
    }
    output.write_all(path.as_os_str().as_encoded_bytes())?;
    output.write_all(b"\n")?;
    Ok(true)
}

fn locate(
    name: &Path,
    search: Option<&OsStr>,
    all: bool,
    output: &mut impl Write,
) -> io::Result<bool> {
    if name.as_os_str().as_encoded_bytes().contains(&b'/') {
        return report(name, output);
    }
    let mut found = false;
    for directory in search.into_iter().flat_map(env::split_paths) {
        let directory = if directory.as_os_str().is_empty() {
            Path::new(".")
        } else {
            &directory
        };
        if report(&directory.join(name), output)? {
            found = true;
            if !all {
                break;
            }
        }
    }
    Ok(found)
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let search = env::var_os("PATH");
        let mut output = io::BufWriter::new(io::stdout().lock());
        let mut status = ExitCode::SUCCESS;
        for name in args.names {
            if !locate(&name, search.as_deref(), args.all, &mut output)? {
                status = ExitCode::FAILURE;
            }
        }
        output.flush()?;
        Ok(status)
    })
}
