use clap::Parser;
use cli_fileattrs::flags::{self, Change};
use cli_schema::Schema;
use std::{io, path::PathBuf, process::ExitCode};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short = 'f', help = "Suppress filesystem errors")]
    silent: bool,
    #[arg(
        allow_hyphen_values = true,
        help = "Single flag change (+FLAGS, -FLAGS or =FLAGS)"
    )]
    mode: String,
    #[arg(required = true, help = "Files and directories to update")]
    paths: Vec<PathBuf>,
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let change = match Change::parse(&args.mode) {
            Ok(value) => value,
            Err(e) => {
                eprintln!("chattr: {e}");
                return Ok(ExitCode::FAILURE);
            }
        };
        let mut status = ExitCode::SUCCESS;
        for path in args.paths {
            if let Err(e) = flags::change(&path, &change) {
                if !args.silent {
                    eprintln!("chattr: {}: {e}", path.display());
                }
                status = ExitCode::FAILURE;
            }
        }
        Ok(status)
    })
}
