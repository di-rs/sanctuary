mod block;
mod frame;
use clap::{ArgAction, ArgGroup, Parser};
use cli_schema::Schema;
use std::{
    ffi::OsStr,
    fs::{self, File},
    io::{self, IsTerminal, Read, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::ExitCode,
};
use tempfile::NamedTempFile;

#[derive(Parser, Schema)]
#[command(version,about,group(ArgGroup::new("action").args(["decompress","compress","test"])))]
#[expect(
    clippy::struct_excessive_bools,
    reason = "The LZ4 command exposes independent action and output flags"
)]
struct Args {
    #[arg(short, long, help = "Decode an LZ4 frame")]
    decompress: bool,
    #[arg(
        short = 'z',
        long,
        help = "Force compression, including inputs named .lz4"
    )]
    compress: bool,
    #[arg(
        short,
        long,
        help = "Verify all frame blocks and checksums without writing data"
    )]
    test: bool,
    #[arg(short = 'c', long, help = "Write to standard output")]
    stdout: bool,
    #[arg(short, long, help = "Replace an existing output file")]
    force: bool,
    #[arg(short,long, action=ArgAction::Count,help="Suppress non-error output")]
    quiet: u8,
    #[arg(short, long, help = "Keep source files (default)")]
    keep: bool,
    #[arg(value_name = "INPUT", help = "Input path or - for standard input")]
    input: Option<PathBuf>,
    #[arg(value_name = "OUTPUT", help = "Output path or - for standard output")]
    output: Option<PathBuf>,
}

fn run(args: &Args) -> io::Result<()> {
    let input = args.input.as_deref().filter(|p| *p != Path::new("-"));
    let decode = args.decompress
        || args.test
        || (!args.compress && input.is_some_and(|p| p.extension() == Some(OsStr::new("lz4"))));
    let input_file = input.map(File::open).transpose()?;
    let input_meta = input_file.as_ref().map(File::metadata).transpose()?;
    let mut reader: Box<dyn Read> = match input_file {
        Some(f) => Box::new(f),
        None => Box::new(io::stdin().lock()),
    };
    let mut transform = |out: &mut dyn Write| {
        if decode {
            frame::decode(&mut reader, out)
        } else {
            frame::encode(&mut reader, out)
        }
    };
    if args.test {
        return transform(&mut io::sink());
    }
    let destination = match (args.output.as_ref(), input) {
        (Some(p), _) if p == Path::new("-") => None,
        (Some(p), _) => Some(p.clone()),
        _ if args.stdout || !io::stdout().is_terminal() => None,
        (None, Some(p)) if decode => Some(p.with_extension("")),
        (None, Some(p)) => {
            let mut dest = p.as_os_str().to_owned();
            dest.push(".lz4");
            Some(PathBuf::from(dest))
        }
        (None, None) => None,
    };
    let Some(path) = destination else {
        if !decode && io::stdout().is_terminal() && !args.stdout && !args.force {
            return Err(io::Error::other(
                "refusing to write compressed data to a terminal",
            ));
        }
        let mut out = io::BufWriter::new(io::stdout().lock());
        transform(&mut out)?;
        return out.flush();
    };
    if let Ok(metadata) = fs::metadata(&path) {
        if input_meta.is_some_and(|m| (m.dev(), m.ino()) == (metadata.dev(), metadata.ino())) {
            return Err(io::Error::other("input and output refer to the same file"));
        }
        if !args.force {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "output already exists",
            ));
        }
        if !metadata.is_file() {
            return Err(io::Error::other("expected a regular output file"));
        }
    }
    let mut temp = NamedTempFile::new_in(
        path.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new(".")),
    )?;
    transform(temp.as_file_mut())?;
    if args.force {
        temp.persist(path)?;
    } else {
        temp.persist_noclobber(path)?;
    }
    Ok(())
}

fn main() -> ExitCode {
    Args::run(|| match run(&Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("lz4: {e}");
            ExitCode::FAILURE
        }
    })
}
