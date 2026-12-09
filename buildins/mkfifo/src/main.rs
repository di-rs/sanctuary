use clap::Parser;
use cli_mode::{ModeSpec, process_mask};
use cli_schema::Schema;
use nix::{
    sys::stat::{Mode, umask},
    unistd::mkfifo,
};
use std::{io, path::PathBuf, process::ExitCode};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short,
        long,
        value_name = "MODE",
        help = "Set octal or symbolic permissions"
    )]
    mode: Option<ModeSpec>,
    #[arg(required = true, value_name = "NAME", help = "One or more FIFO paths")]
    names: Vec<PathBuf>,
}

fn main() -> ExitCode {
    Args::run(|| {
        let args = Args::parse();
        let mask = process_mask();
        let mode = args
            .mode
            .as_ref()
            .map_or(0o666 & !mask, |m| m.apply(0o666, mask, false));
        if mode & !0o777 != 0 {
            eprintln!("mkfifo: mode must specify permission bits only");
            return ExitCode::FAILURE;
        }
        let Ok(bits) = mode.try_into() else {
            return ExitCode::FAILURE;
        };
        let bits = Mode::from_bits_truncate(bits);
        let original = umask(Mode::empty());
        let mut status = ExitCode::SUCCESS;
        for name in args.names {
            if let Err(error) = mkfifo(&name, bits) {
                eprintln!("mkfifo: {}: {}", name.display(), io::Error::from(error));
                status = ExitCode::FAILURE;
            }
        }
        umask(original);
        status
    })
}
