use clap::{
    Parser,
    builder::{OsStringValueParser, TypedValueParser},
};
use cli_schema::Schema;
use std::{
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'e',
        long = "canonicalize-existing",
        help = "Require every component to exist"
    )]
    existing: bool,
    #[arg(short = 'q', long, help = "Suppress path diagnostics")]
    quiet: bool,
    #[arg(short = 'z', long, help = "Terminate paths with NUL")]
    zero: bool,
    #[arg(value_parser = OsStringValueParser::new().map(PathBuf::from), required = true, value_name = "FILE")]
    files: Vec<PathBuf>,
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let mut writer = io::BufWriter::new(io::stdout().lock());
        let mut status = ExitCode::SUCCESS;
        for path in &args.files {
            match realpath::resolve(path, args.existing) {
                Ok(resolved) => {
                    writer.write_all(resolved.as_os_str().as_encoded_bytes())?;
                    writer.write_all(if args.zero { b"\0" } else { b"\n" })?;
                }
                Err(error) => {
                    if !args.quiet {
                        eprintln!("realpath: {}: {error}", path.display());
                    }
                    status = ExitCode::FAILURE;
                }
            }
        }
        writer.flush()?;
        Ok(status)
    })
}
