use clap::Parser;
use cli_schema::Schema;
use std::{
    io::{self, Write},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'T',
        value_name = "TERM",
        help = "Read the named terminal entry"
    )]
    terminal: Option<String>,
    #[arg(help = "Boolean, numeric or string capability name")]
    capability: String,
    #[arg(
        value_name = "PARAM",
        allow_hyphen_values = true,
        help = "Parameters for the control sequence"
    )]
    params: Vec<String>,
}

fn main() -> ExitCode {
    Args::run(|| {
        let args = Args::parse();
        let db = match cli_terminal::load(args.terminal.as_deref()) {
            Ok(db) => db,
            Err((status, message)) => {
                eprintln!("tput: {message}");
                return ExitCode::from(status);
            }
        };
        let mut out = io::stdout().lock();
        let variable = match args.capability.as_str() {
            "cols" | "columns" => Some("COLUMNS"),
            "lines" => Some("LINES"),
            _ => None,
        };
        if args.terminal.is_none()
            && let Some(n) = variable
                .and_then(|v| std::env::var(v).ok())
                .and_then(|s| s.parse::<u32>().ok())
                .filter(|n| *n > 0)
        {
            return if writeln!(out, "{n}").is_ok() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            };
        }
        match cli_terminal::capability(&db, &args.capability, &args.params, &mut out) {
            Ok(n) => {
                if n == 4 {
                    eprintln!("tput: unknown terminfo capability '{}'", args.capability);
                }
                ExitCode::from(n)
            }
            Err(e) => {
                eprintln!("tput: {e}");
                ExitCode::from(2)
            }
        }
    })
}
