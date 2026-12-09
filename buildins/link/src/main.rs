use clap::Parser;
use cli_schema::Schema;
use std::{fs, path::PathBuf, process::ExitCode};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(help = "Existing file to link")]
    source: PathBuf,
    #[arg(help = "New directory entry")]
    destination: PathBuf,
}

fn main() -> ExitCode {
    Args::run(|| {
        let args = Args::parse();
        match fs::hard_link(&args.source, &args.destination) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!(
                    "link: {} -> {}: {error}",
                    args.source.display(),
                    args.destination.display()
                );
                ExitCode::FAILURE
            }
        }
    })
}
