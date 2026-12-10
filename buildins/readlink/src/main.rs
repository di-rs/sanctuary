use clap::{
    Parser,
    builder::{OsStringValueParser, TypedValueParser},
};
use cli_schema::Schema;
use std::{
    fs,
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

#[expect(
    clippy::struct_excessive_bools,
    reason = "Each switch exposes a distinct command-line option."
)]
#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'f',
        long,
        conflicts_with = "existing",
        help = "Resolve an absolute path, allowing a missing last component"
    )]
    canonicalize: bool,
    #[arg(
        short = 'e',
        long = "canonicalize-existing",
        help = "Resolve an existing path"
    )]
    existing: bool,
    #[arg(short = 'n', long, help = "Omit the delimiter for a single operand")]
    no_newline: bool,
    #[arg(short = 'z', long, help = "Terminate paths with NUL")]
    zero: bool,
    #[arg(short = 'v', long, help = "Report path errors on stderr")]
    verbose: bool,
    #[arg(value_parser = OsStringValueParser::new().map(PathBuf::from), required = true, value_name = "FILE")]
    files: Vec<PathBuf>,
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let mut writer = io::BufWriter::new(io::stdout().lock());
        let mut status = ExitCode::SUCCESS;
        if args.no_newline && args.files.len() > 1 {
            eprintln!("readlink: ignoring --no-newline with multiple arguments");
        }
        for path in &args.files {
            let result = if args.existing || args.canonicalize {
                realpath::resolve(path, args.existing)
            } else {
                fs::read_link(path)
            };
            match result {
                Ok(target) => {
                    writer.write_all(target.as_os_str().as_encoded_bytes())?;
                    if !args.no_newline || args.files.len() > 1 {
                        writer.write_all(if args.zero { b"\0" } else { b"\n" })?;
                    }
                }
                Err(error) => {
                    if args.verbose {
                        eprintln!("readlink: {}: {error}", path.display());
                    }
                    status = ExitCode::FAILURE;
                }
            }
        }
        writer.flush()?;
        Ok(status)
    })
}
