use clap::Parser;
use cli_schema::Schema;
use std::{
    io::{self, Write},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short, long, help = "Print the name up to the first dot")]
    short: bool,
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let hostname = nix::unistd::gethostname()?;
        let name = hostname.as_encoded_bytes();
        let value = if args.short {
            name.split(|&b| b == b'.').next().unwrap_or_default()
        } else {
            name
        };
        let mut output = io::stdout().lock();
        output.write_all(value)?;
        output.write_all(b"\n")?;
        Ok(ExitCode::SUCCESS)
    })
}
