use clap::Parser;
use cli_schema::Schema;
use std::{
    fs::File,
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 's',
        long,
        visible_alias = "silent",
        conflicts_with = "verbose",
        help = "Report equality using exit status alone"
    )]
    quiet: bool,
    #[arg(
        short = 'l',
        long,
        help = "List all differing byte positions and octal values"
    )]
    verbose: bool,
    #[arg(
        short = 'n',
        long = "bytes",
        value_name = "LIMIT",
        help = "Compare at most LIMIT bytes"
    )]
    limit: Option<u64>,
    #[arg(short = 'i', long = "ignore-initial", value_parser = skips, value_name = "SKIP[:SKIP2]", conflicts_with = "skip1", help = "Ignore an initial byte count on each input")]
    skips: Option<(u64, u64)>,
    #[arg(value_name = "FILE1")]
    first: PathBuf,
    #[arg(value_name = "FILE2", default_value = "-")]
    second: PathBuf,
    #[arg(value_name = "SKIP1")]
    skip1: Option<u64>,
    #[arg(value_name = "SKIP2")]
    skip2: Option<u64>,
}

fn skips(value: &str) -> Result<(u64, u64), String> {
    let (a, b) = value.split_once(':').unwrap_or((value, value));
    let parse = |s: &str| s.parse::<u64>().map_err(|e| e.to_string());
    Ok((parse(a)?, parse(b)?))
}

fn source(path: &Path) -> io::Result<Box<dyn BufRead>> {
    if path == Path::new("-") {
        Ok(Box::new(io::stdin().lock()))
    } else {
        File::open(path)
            .map(|file| -> Box<dyn BufRead> { Box::new(BufReader::new(file)) })
            .map_err(|err| io::Error::other(format!("{}: {err}", path.display())))
    }
}

fn compare(args: &Args, out: &mut impl Write) -> io::Result<bool> {
    let (skip1, skip2) = args
        .skips
        .unwrap_or_else(|| (args.skip1.unwrap_or(0), args.skip2.unwrap_or(0)));
    if args.first == Path::new("-") && args.second == args.first {
        return if skip1 == skip2 {
            Ok(true)
        } else {
            Err(io::Error::other(
                "cannot skip different offsets on the same standard input",
            ))
        };
    }
    let mut left = source(&args.first)?;
    let mut right = source(&args.second)?;
    io::copy(&mut (&mut *left).take(skip1), &mut io::sink())?;
    io::copy(&mut (&mut *right).take(skip2), &mut io::sink())?;
    let limit = args.limit.unwrap_or(u64::MAX);
    let mut offset = 0_u64;
    let mut line = 1_u64;
    let mut equal = true;
    while offset < limit {
        let a = left.fill_buf()?;
        let b = right.fill_buf()?;
        if a.is_empty() || b.is_empty() {
            if a.is_empty() != b.is_empty() {
                if !args.quiet {
                    eprintln!(
                        "cmp: EOF on {}",
                        if a.is_empty() {
                            &args.first
                        } else {
                            &args.second
                        }
                        .display()
                    );
                }
                equal = false;
            }
            break;
        }
        let count = a
            .len()
            .min(b.len())
            .min(usize::try_from(limit.saturating_sub(offset)).unwrap_or(usize::MAX));
        let (a, _) = a.split_at(count);
        let (b, _) = b.split_at(count);
        if a == b {
            if !args.quiet && !args.verbose {
                line = line.saturating_add(
                    u64::try_from(memchr::memchr_iter(b'\n', a).count()).unwrap_or(u64::MAX),
                );
            }
            offset = offset.saturating_add(u64::try_from(count).unwrap_or(u64::MAX));
        } else {
            if args.quiet {
                return Ok(false);
            }
            equal = false;
            for (&first, &second) in a.iter().zip(b) {
                offset = offset.saturating_add(1);
                if first != second {
                    if args.verbose {
                        writeln!(out, "{offset} {first:3o} {second:3o}")?;
                    } else {
                        writeln!(
                            out,
                            "{} {} differ: char {offset}, line {line}",
                            args.first.display(),
                            args.second.display()
                        )?;
                        return Ok(false);
                    }
                }
                line = line.saturating_add(u64::from(first == b'\n'));
            }
        }
        left.consume(count);
        right.consume(count);
    }
    Ok(equal)
}

fn main() -> ExitCode {
    Args::run(|| {
        let args = Args::parse();
        let mut out = io::BufWriter::new(io::stdout().lock());
        match compare(&args, &mut out).and_then(|equal| out.flush().map(|()| equal)) {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::FAILURE,
            Err(error) => {
                if !args.quiet {
                    eprintln!("cmp: {error}");
                }
                ExitCode::from(2)
            }
        }
    })
}
