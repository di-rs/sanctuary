use clap::Parser;
use cli_compression::Options;
use cli_schema::Schema;
use std::{
    io::{self, Read, Write},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[command(flatten)]
    options: Options,
}

fn transform(input: &mut dyn Read, output: &mut dyn Write, decode: bool) -> io::Result<()> {
    if decode {
        io::copy(&mut flate2::read::MultiGzDecoder::new(input), output)?;
    } else {
        let mut encoder = flate2::write::GzEncoder::new(output, flate2::Compression::default());
        io::copy(input, &mut encoder)?;
        encoder.finish()?;
    }
    Ok(())
}

fn main() -> ExitCode {
    Args::run(|| cli_compression::run("gzip", ".gz", false, &Args::parse().options, transform))
}
