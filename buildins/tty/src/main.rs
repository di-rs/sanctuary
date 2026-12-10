use clap::Parser;
use cli_schema::Schema;
use nix::{errno::Errno, unistd::ttyname};
use std::{
    io::{self, Write},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short,
        long,
        visible_alias = "quiet",
        help = "Only set the exit status"
    )]
    silent: bool,
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let mut output = io::stdout().lock();
        match ttyname(io::stdin()) {
            Ok(path) => {
                if !args.silent {
                    output.write_all(path.as_os_str().as_encoded_bytes())?;
                    output.write_all(b"\n")?;
                }
                Ok(ExitCode::SUCCESS)
            }
            Err(Errno::ENOTTY | Errno::EBADF) => {
                if !args.silent {
                    output.write_all(b"not a tty\n")?;
                }
                Ok(ExitCode::FAILURE)
            }
            Err(error) => {
                eprintln!("tty: {error}");
                Ok(ExitCode::from(3))
            }
        }
    })
}
