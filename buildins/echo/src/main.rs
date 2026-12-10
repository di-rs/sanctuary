use clap::Parser;
use std::{
    ffi::OsString,
    io::{self, Write},
};

#[derive(Debug, Parser)]
#[command(author, version, about)]
/// Print arguments separated by spaces.
#[derive(cli_schema::Schema)]
struct Args {
    /// Input text
    text: Vec<OsString>,

    /// Do not print newline
    #[arg(short('n'))]
    omit_newline: bool,
}

fn main() -> std::process::ExitCode {
    cli_log::run("echo", |Args { text, omit_newline }| {
        let ending = if omit_newline { &b""[..] } else { b"\n" };
        let mut stdout = std::io::stdout().lock();
        let result: io::Result<()> = (|| {
            let mut separator = &b""[..];
            for item in text {
                stdout.write_all(separator)?;
                stdout.write_all(item.as_encoded_bytes())?;
                separator = b" ";
            }
            stdout.write_all(ending)?;
            stdout.flush()
        })();
        match result {
            Ok(()) => 0,
            Err(error) => {
                cli_log::diagnostic!("Error: {error}");
                1
            }
        }
    })
}
