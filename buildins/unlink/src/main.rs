use clap::Parser;
use cli_schema::Schema;
use std::{fs, path::PathBuf, process::ExitCode};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(help = "Directory entry to remove")]
    name: PathBuf,
}

fn main() -> ExitCode {
    Args::run(|| {
        let args = Args::parse();
        match fs::remove_file(&args.name) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("unlink: {}: {error}", args.name.display());
                ExitCode::FAILURE
            }
        }
    })
}
