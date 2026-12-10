use clap::Parser;
use cli_schema::Schema;
use std::{
    fs::File,
    io::{self, BufRead, BufReader, Write},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short = '0', long, help = "Separate records with NUL")]
    zero: bool,
    #[arg(
        value_name = "FILE",
        help = "Files to read in order (default: standard input)"
    )]
    files: Vec<PathBuf>,
}

fn reverse(mut input: impl BufRead, out: &mut impl Write, separator: u8) -> io::Result<()> {
    let mut record = Vec::new();
    while input.read_until(separator, &mut record)? != 0 {
        let terminated = record.last() == Some(&separator);
        if terminated {
            record.pop();
        }
        if record.is_ascii() {
            record.reverse();
            out.write_all(&record)?;
        } else {
            let text = std::str::from_utf8(&record).map_err(io::Error::other)?;
            for ch in text.chars().rev() {
                out.write_all(ch.encode_utf8(&mut [0; 4]).as_bytes())?;
            }
        }
        if terminated {
            out.write_all(&[separator])?;
        }
        record.clear();
    }
    Ok(())
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let separator = if args.zero { 0 } else { b'\n' };
        let mut out = io::BufWriter::new(io::stdout().lock());
        let mut status = ExitCode::SUCCESS;
        if args.files.is_empty() {
            reverse(io::stdin().lock(), &mut out, separator)?;
        }
        for file in args.files {
            if let Err(error) =
                File::open(&file).and_then(|f| reverse(BufReader::new(f), &mut out, separator))
            {
                eprintln!("rev: {}: {error}", file.display());
                status = ExitCode::FAILURE;
            }
        }
        out.flush()?;
        Ok(status)
    })
}
