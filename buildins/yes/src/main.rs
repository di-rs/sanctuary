use clap::Parser;
use cli_schema::Schema;
use signal_hook::{consts::SIGPIPE, low_level::emulate_default_handler};
use std::{
    ffi::OsString,
    io::{self, Write},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        value_name = "STRING",
        help = "Words joined by spaces, with y as the default"
    )]
    words: Vec<OsString>,
}

fn repeat(words: &[OsString]) -> io::Result<()> {
    let mut line = Vec::new();
    if words.is_empty() {
        line.push(b'y');
    }
    for (index, word) in words.iter().enumerate() {
        if index != 0 {
            line.push(b' ');
        }
        line.extend_from_slice(word.as_encoded_bytes());
    }
    line.push(b'\n');
    let block = line.repeat(
        65536_usize
            .checked_div(line.len())
            .unwrap_or_default()
            .max(1),
    );
    let mut output = io::stdout().lock();
    loop {
        output.write_all(&block)?;
    }
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| match repeat(&Args::parse().words) {
        Ok(()) => Ok(ExitCode::SUCCESS),
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => {
            emulate_default_handler(SIGPIPE)?;
            Ok(ExitCode::from(141))
        }
        Err(error) => {
            eprintln!("yes: {error}");
            Ok(ExitCode::FAILURE)
        }
    })
}
