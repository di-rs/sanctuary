use clap::Parser;
use cli_schema::Schema;
use std::{
    collections::HashMap,
    fs::File,
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short,
        long,
        conflicts_with = "input_range",
        help = "Shuffle command-line operands as individual records"
    )]
    echo: bool,
    #[arg(
        short = 'i',
        long,
        value_name = "LO-HI",
        conflicts_with = "operands",
        help = "Shuffle integers in an inclusive range"
    )]
    input_range: Option<String>,
    #[arg(
        short = 'n',
        long,
        value_name = "COUNT",
        help = "Write at most COUNT records"
    )]
    head_count: Option<u64>,
    #[arg(short, long, help = "Choose records with replacement")]
    repeat: bool,
    #[arg(short = 'z', long, help = "Separate records with NUL")]
    zero_terminated: bool,
    #[arg(short, long, value_name = "FILE", help = "Write the result to FILE")]
    output: Option<PathBuf>,
    #[arg(
        value_name = "OPERAND",
        help = "Input file (default stdin) or records with --echo"
    )]
    operands: Vec<PathBuf>,
}

fn range(source: &str) -> io::Result<(u128, u128)> {
    let bounds = source
        .split_once('-')
        .and_then(|(lo, hi)| Some((lo.parse::<u64>().ok()?, hi.parse::<u64>().ok()?)));
    let (lo, hi) = bounds
        .ok_or_else(|| io::Error::other("expected a range of unsigned 64-bit integers LO-HI"))?;
    let end = u128::from(hi).saturating_add(1);
    let start = u128::from(lo);
    let length = end
        .checked_sub(start)
        .ok_or_else(|| io::Error::other("invalid input range"))?;
    Ok((start, length))
}

fn sample(
    size: u128,
    repeat: bool,
    count: Option<u64>,
    mut emit: impl FnMut(u128) -> io::Result<()>,
) -> io::Result<()> {
    if repeat {
        if size == 0 && count != Some(0) {
            return Err(io::Error::other("no lines to repeat"));
        }
        match count {
            Some(limit) => {
                for _ in 0..limit {
                    emit(fastrand::u128(..size))?;
                }
            }
            None => loop {
                emit(fastrand::u128(..size))?;
            },
        }
    } else {
        let limit = count.map_or(size, |n| u128::from(n).min(size));
        let mut swaps = HashMap::new();
        for index in 0..limit {
            let selected = fastrand::u128(index..size);
            let record = swaps.remove(&selected).unwrap_or(selected);
            if selected != index {
                let replacement = swaps.remove(&index).unwrap_or(index);
                swaps.insert(selected, replacement);
            }
            emit(record)?;
        }
    }
    Ok(())
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let separator = if args.zero_terminated { 0 } else { b'\n' };
        let bounds = args.input_range.as_deref().map(range).transpose()?;
        let mut data = Vec::new();
        let mut lines = Vec::new();
        if args.echo {
            lines.extend(
                args.operands
                    .iter()
                    .map(|line| line.as_os_str().as_encoded_bytes()),
            );
        } else if bounds.is_none() {
            if args.operands.len() > 1 {
                return Err(io::Error::other("expected at most one input file"));
            }
            cli_input::for_each(&args.operands, |input| {
                if args.head_count != Some(0) {
                    input.read_to_end(&mut data)?;
                }
                Ok(())
            })?;
            lines.extend(
                data.split_inclusive(|byte| *byte == separator)
                    .map(|line| line.strip_suffix(&[separator]).unwrap_or(line)),
            );
        }
        let out: Box<dyn Write> = match args.output {
            Some(path) => Box::new(File::create(path)?),
            None => Box::new(io::stdout().lock()),
        };
        let mut out = io::BufWriter::new(out);
        if let Some((start, size)) = bounds {
            sample(size, args.repeat, args.head_count, |index| {
                write!(out, "{}", start.saturating_add(index))?;
                out.write_all(&[separator])
            })?;
        } else {
            let size = u128::try_from(lines.len()).map_err(io::Error::other)?;
            sample(size, args.repeat, args.head_count, |index| {
                let line = usize::try_from(index)
                    .ok()
                    .and_then(|i| lines.get(i))
                    .ok_or_else(|| io::Error::other("index outside input"))?;
                out.write_all(line)?;
                out.write_all(&[separator])
            })?;
        }
        out.flush()?;
        Ok(ExitCode::SUCCESS)
    })
}
