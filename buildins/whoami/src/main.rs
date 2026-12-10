use clap::Parser;
use cli_schema::Schema;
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
        let Some(name) = uzers::get_effective_username() else {
            eprintln!(
                "whoami: no account name for effective user ID {}",
                uzers::get_effective_uid()
            );
            return Ok(ExitCode::FAILURE);
        };
        let mut output = io::stdout().lock();
        output.write_all(name.as_encoded_bytes())?;
        output.write_all(b"\n")?;
        Ok(ExitCode::SUCCESS)
    })
}
