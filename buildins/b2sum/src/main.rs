mod blake2b;
use clap::Parser;
use cli_schema::Schema;
use std::{io, process::ExitCode};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'l',
        long,
        default_value_t = 512,
        help = "Digest length in bits: 8 through 512, in multiples of 8; 0 selects 512"
    )]
    length: u16,
    #[command(flatten)]
    options: cli_digest::Options,
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        if args.length > 512 || !args.length.is_multiple_of(8) {
            eprintln!("b2sum: invalid digest length: {}", args.length);
            return Ok(ExitCode::FAILURE);
        }
        let bytes = if args.length == 0 {
            64
        } else {
            usize::from(args.length / 8)
        };
        cli_digest::run_with("BLAKE2b", bytes, 1..=64, &args.options, blake2b::hash)
    })
}
