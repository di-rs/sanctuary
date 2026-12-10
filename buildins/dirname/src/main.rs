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

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let mut output = io::BufWriter::new(io::stdout().lock());
        for name in &args.names {
            output.write_all(dirname::dirname(name.as_encoded_bytes()))?;
            output.write_all(if args.zero { b"\0" } else { b"\n" })?;
        }
        output.flush()?;
        Ok(ExitCode::SUCCESS)
    })
}
