use clap::Parser;
use cli_schema::Schema;
use std::{
    ffi::{OsStr, OsString},
    io::{self, Write},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short = 'a', long, help = "Treat every operand as a name")]
    multiple: bool,

    #[arg(short, long, help = "Remove SUFFIX from each name")]
    suffix: Option<OsString>,

    #[arg(short = 'z', long, help = "End each result with a NUL byte")]
    zero: bool,

    #[arg(
        required = true,
        value_name = "NAME",
        help = "Path, optionally followed by a suffix"
    )]
    names: Vec<OsString>,
}

fn basename<'a>(path: &'a [u8], suffix: &[u8]) -> &'a [u8] {
    let last = path
        .rsplit(|byte| *byte == b'/')
        .find(|part| !part.is_empty())
        .unwrap_or(if path.is_empty() { b"" } else { b"/" });
    last.strip_suffix(suffix)
        .filter(|stem| !stem.is_empty())
        .unwrap_or(last)
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let paths = args.names.as_slice();
        let (names, suffix) = match paths {
            _ if args.multiple || args.suffix.is_some() => (paths, args.suffix.as_deref()),
            [name, suffix] => (std::slice::from_ref(name), Some(suffix.as_os_str())),
            [_] => (paths, None),
            _ => {
                eprintln!(
                    "basename: expected a name and optional suffix; use -a for multiple names"
                );
                return Ok(ExitCode::FAILURE);
            }
        };
        let suffix = suffix.map_or(&[][..], OsStr::as_encoded_bytes);
        let mut output = io::BufWriter::new(io::stdout().lock());
        for name in names {
            output.write_all(basename(name.as_encoded_bytes(), suffix))?;
            output.write_all(if args.zero { b"\0" } else { b"\n" })?;
        }
        output.flush()?;
        Ok(ExitCode::SUCCESS)
    })
}
