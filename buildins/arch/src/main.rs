use clap::Parser;
use cli_schema::Schema;
use nix::sys::utsname::uname;
use std::{
    io::{self, Write},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        Args::parse();
        let system = uname()?;
        let mut stdout = io::stdout().lock();
        stdout.write_all(system.machine().as_encoded_bytes())?;
        stdout.write_all(b"\n")?;
        Ok(ExitCode::SUCCESS)
    })
}
