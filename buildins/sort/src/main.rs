use clap::Parser;
use cli_schema::Schema;
use std::{
    cmp::Ordering,
    fs::File,
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each field is an independent CLI switch"
)]
struct Args {
    #[arg(short = 'n', long, help = "Compare signed decimal prefixes exactly")]
    numeric_sort: bool,
    #[arg(short, long, help = "Reverse the comparison order")]
    reverse: bool,
    #[arg(short, long, help = "Keep the first record for each equal key")]
    unique: bool,
    #[arg(
        short = 'f',
        long,
        help = "Compare ASCII letters without case distinctions"
    )]
    ignore_case: bool,
    #[arg(short, long, help = "Preserve input order for equal keys")]
    stable: bool,
    #[arg(short = 'z', long, help = "Use NUL instead of newline")]
    zero_terminated: bool,
    #[arg(
        short,
        long,
        value_name = "FILE",
        help = "Write the sorted records to FILE"
    )]
    output: Option<PathBuf>,
    #[arg(
        value_name = "FILE",
        help = "Files to read in order, or - for standard input"
    )]
    files: Vec<PathBuf>,
}

#[derive(Eq, Ord, PartialEq, PartialOrd)]
struct Magnitude<'a> {
    digits: usize,
    integer: &'a [u8],
    fraction: &'a [u8],
}

fn take_digits(input: &[u8]) -> (&[u8], &[u8]) {
    input.split_at(
        input
            .iter()
            .position(|byte| !byte.is_ascii_digit())
            .unwrap_or(input.len()),
    )
}

fn decimal(input: &[u8]) -> (bool, Magnitude<'_>) {
    let start = input
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t'))
        .unwrap_or(input.len());
    let (_, number) = input.split_at(start);
    let negative = number.starts_with(b"-");
    let (integer, rest) = take_digits(number.strip_prefix(b"-").unwrap_or(number));
    let significant = integer
        .iter()
        .position(|byte| *byte != b'0')
        .unwrap_or(integer.len());
    let (_, integer) = integer.split_at(significant);
    let fraction = rest
        .strip_prefix(b".")
        .map_or(&[][..], |digits| take_digits(digits).0);
    let last = fraction
        .iter()
        .rposition(|byte| *byte != b'0')
        .map_or(0, |i| i.saturating_add(1));
    let (fraction, _) = fraction.split_at(last);
    (
        negative && !(integer.is_empty() && fraction.is_empty()),
        Magnitude {
            digits: integer.len(),
            integer,
            fraction,
        },
    )
}

impl Args {
    fn compare(&self, left: &[u8], right: &[u8]) -> Ordering {
        if self.numeric_sort {
            let (left_negative, left_value) = decimal(left);
            let (right_negative, right_value) = decimal(right);
            right_negative.cmp(&left_negative).then_with(|| {
                if left_negative {
                    right_value.cmp(&left_value)
                } else {
                    left_value.cmp(&right_value)
                }
            })
        } else if self.ignore_case {
            left.iter()
                .map(u8::to_ascii_uppercase)
                .cmp(right.iter().map(u8::to_ascii_uppercase))
        } else {
            left.cmp(right)
        }
    }

    fn sort(&self) -> io::Result<()> {
        let separator = if self.zero_terminated { 0 } else { b'\n' };
        let mut data = Vec::new();
        cli_input::for_each(&self.files, |input| {
            if input.read_to_end(&mut data)? > 0 && data.last() != Some(&separator) {
                data.push(separator);
            }
            Ok(())
        })?;
        let mut records: Vec<_> = data
            .split_inclusive(|byte| *byte == separator)
            .map(|record| record.strip_suffix(&[separator]).unwrap_or(record))
            .collect();
        let compare = |left: &&[u8], right: &&[u8]| {
            let primary = self.compare(left, right);
            let order = if self.stable || self.unique {
                primary
            } else {
                primary.then_with(|| left.cmp(right))
            };
            if self.reverse { order.reverse() } else { order }
        };
        if self.stable || self.unique {
            records.sort_by(compare);
        } else {
            records.sort_unstable_by(compare);
        }
        if self.unique {
            records.dedup_by(|left, right| self.compare(left, right).is_eq());
        }
        let out: Box<dyn Write> = match &self.output {
            Some(path) => Box::new(File::create(path)?),
            None => Box::new(io::stdout().lock()),
        };
        let mut out = io::BufWriter::new(out);
        for record in records {
            out.write_all(record)?;
            out.write_all(&[separator])?;
        }
        out.flush()
    }
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| Args::parse().sort().map(|()| ExitCode::SUCCESS))
}
