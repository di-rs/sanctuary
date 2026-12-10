use clap::Parser;
use cli_schema::Schema;
use std::{
    ffi::OsString,
    fs::File,
    io::{self, BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short,
        long,
        default_value = "\t",
        value_name = "LIST",
        help = "Cycle through these delimiter bytes"
    )]
    delimiters: OsString,
    #[arg(short, long, help = "Join records within each file")]
    serial: bool,
    #[arg(short = 'z', long, help = "Use NUL as the record terminator")]
    zero_terminated: bool,
    #[arg(
        default_value = "-",
        value_name = "FILE",
        help = "Input files, or - for standard input"
    )]
    files: Vec<PathBuf>,
}

fn delimiters(list: &[u8]) -> io::Result<Vec<Option<u8>>> {
    let mut bytes = list.iter().copied();
    let mut result = Vec::new();
    while let Some(b) = bytes.next() {
        let delimiter = if b == b'\\' {
            match bytes
                .next()
                .ok_or_else(|| io::Error::other("delimiter list ends with a backslash"))?
            {
                b'0' => None,
                b't' => Some(b'\t'),
                b'n' => Some(b'\n'),
                b'r' => Some(b'\r'),
                b'b' => Some(8),
                b'f' => Some(12),
                b'v' => Some(11),
                other => Some(other),
            }
        } else {
            Some(b)
        };
        result.push(delimiter);
    }
    if result.is_empty() {
        result.push(None);
    }
    Ok(result)
}

enum Source {
    Stdin,
    File(BufReader<File>),
}

impl Source {
    fn open(path: &Path) -> io::Result<Self> {
        if path == Path::new("-") {
            Ok(Self::Stdin)
        } else {
            File::open(path)
                .map(BufReader::new)
                .map(Self::File)
                .map_err(|e| io::Error::other(format!("{}: {e}", path.display())))
        }
    }
    fn read(
        &mut self,
        stdin: &mut impl BufRead,
        terminator: u8,
        buffer: &mut Vec<u8>,
    ) -> io::Result<bool> {
        buffer.clear();
        let length = match self {
            Self::Stdin => stdin.read_until(terminator, buffer)?,
            Self::File(f) => f.read_until(terminator, buffer)?,
        };
        if buffer.last() == Some(&terminator) {
            buffer.pop();
        }
        Ok(length != 0)
    }
}

fn separator(
    output: &mut impl Write,
    delimiters: &mut impl Iterator<Item = Option<u8>>,
) -> io::Result<()> {
    if let Some(Some(byte)) = delimiters.next() {
        output.write_all(&[byte])?;
    }
    Ok(())
}

fn merge(args: &Args, out: &mut impl Write) -> io::Result<()> {
    let delimiters = delimiters(args.delimiters.as_encoded_bytes())?;
    let cycle = || delimiters.iter().copied().cycle();
    let term = if args.zero_terminated { 0 } else { b'\n' };
    let mut stdin = io::stdin().lock();
    let mut line = Vec::new();
    if args.serial {
        for file in &args.files {
            let mut input = Source::open(file)?;
            let mut separators = cycle();
            let mut first = true;
            while input.read(&mut stdin, term, &mut line)? {
                if !first {
                    separator(out, &mut separators)?;
                }
                out.write_all(&line)?;
                first = false;
            }
            out.write_all(&[term])?;
        }
    } else {
        let mut sources = args
            .files
            .iter()
            .map(|p| Source::open(p))
            .collect::<io::Result<Vec<_>>>()?;
        let mut row = Vec::new();
        loop {
            let mut nonempty = false;
            let mut separators = cycle();
            row.clear();
            for (index, source) in sources.iter_mut().enumerate() {
                if index != 0 {
                    separator(&mut row, &mut separators)?;
                }
                nonempty |= source.read(&mut stdin, term, &mut line)?;
                row.extend_from_slice(&line);
            }
            if !nonempty {
                break;
            }
            out.write_all(&row)?;
            out.write_all(&[term])?;
        }
    }
    out.flush()
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        merge(&Args::parse(), &mut io::BufWriter::new(io::stdout().lock()))?;
        Ok(ExitCode::SUCCESS)
    })
}
