use clap::Parser;
use cli_schema::Schema;
use std::{
    ffi::OsString,
    io::{self, Write},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short = 'z', long, help = "End each result with a NUL byte")]
    zero: bool,

    #[arg(
        required = true,
        value_name = "NAME",
        help = "Path whose directory to print"
    )]
    names: Vec<OsString>,
}

fn trim_slashes(mut path: &[u8]) -> &[u8] {
    while let Some(rest) = path.strip_suffix(b"/") {
        path = rest;
    }
    path
}

fn dirname(path: &[u8]) -> &[u8] {
    let trimmed = trim_slashes(path);
    if trimmed.is_empty() && !path.is_empty() {
        return b"/";
    }
    let Some(parent) = trimmed.rsplitn(2, |byte| *byte == b'/').nth(1) else {
        return b".";
    };
    let parent = trim_slashes(parent);
    if parent.is_empty() { b"/" } else { parent }
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let mut output = io::BufWriter::new(io::stdout().lock());
        for name in &args.names {
            output.write_all(dirname(name.as_encoded_bytes()))?;
            output.write_all(if args.zero { b"\0" } else { b"\n" })?;
        }
        output.flush()?;
        Ok(ExitCode::SUCCESS)
    })
}
