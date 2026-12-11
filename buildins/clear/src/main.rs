use clap::Parser;
use cli_schema::Schema;
use std::{io, process::ExitCode};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'T',
        value_name = "TERM",
        help = "Read the named terminal entry"
    )]
    terminal: Option<String>,
    #[arg(short = 'x', help = "Preserve scrollback")]
    preserve: bool,
}

fn main() -> ExitCode {
    Args::run(|| {
        let args = Args::parse();
        let db = match cli_terminal::load(args.terminal.as_deref()) {
            Ok(db) => db,
            Err((status, message)) => {
                eprintln!("clear: {message}");
                return ExitCode::from(status);
            }
        };
        match cli_terminal::clear(&db, !args.preserve, &mut io::stdout().lock()) {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::FAILURE,
            Err(error) => {
                eprintln!("clear: {error}");
                ExitCode::FAILURE
            }
        }
    })
}
