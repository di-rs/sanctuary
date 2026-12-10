use clap::Parser;
use cli_schema::Schema;
use std::{
    cmp::Ordering,
    ffi::OsString,
    io::{self, Write},
    num::NonZeroUsize,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = '1',
        value_name = "FIELD",
        conflicts_with = "both",
        help = "Join field in the first file (1-based)"
    )]
    left: Option<NonZeroUsize>,
    #[arg(
        short = '2',
        value_name = "FIELD",
        conflicts_with = "both",
        help = "Join field in the second file (1-based)"
    )]
    right: Option<NonZeroUsize>,
    #[arg(
        short = 'j',
        value_name = "FIELD",
        help = "Join field in both files (1-based)"
    )]
    both: Option<NonZeroUsize>,
    #[arg(
        short = 't',
        value_name = "CHAR",
        help = "Use one byte to separate fields (empty selects the entire record)"
    )]
    delimiter: Option<OsString>,
    #[arg(short = 'a', value_name = "1|2", value_parser = clap::value_parser!(u8).range(1..=2), help = "Also print unpaired lines from the selected file")]
    unpaired: Vec<u8>,
    #[arg(short = 'v', value_name = "1|2", value_parser = clap::value_parser!(u8).range(1..=2), help = "Print unpaired lines and suppress matched lines")]
    only_unpaired: Vec<u8>,
    #[arg(
        short = 'i',
        long,
        help = "Compare keys without ASCII case distinctions"
    )]
    ignore_case: bool,
    #[arg(short = 'z', long, help = "Read and write NUL-terminated records")]
    zero_terminated: bool,
    #[arg(
        short = 'e',
        value_name = "STRING",
        default_value = "",
        help = "Replace empty output fields with STRING"
    )]
    empty: OsString,
    #[arg(value_name = "FILE1", help = "First input sorted by join field")]
    file1: PathBuf,
    #[arg(value_name = "FILE2", help = "Second input sorted by join field")]
    file2: PathBuf,
}

struct Row<'a> {
    key: &'a [u8],
    fields: Vec<&'a [u8]>,
}

fn rows<'a>(data: &'a [u8], sep: u8, delimiter: Option<&[u8]>, index: usize) -> Vec<Row<'a>> {
    data.split_inclusive(|b| *b == sep)
        .map(|record| {
            let line = record.strip_suffix(&[sep]).unwrap_or(record);
            let fields: Vec<_> = match delimiter {
                Some(&[byte]) => line.split(|b| *b == byte).collect(),
                Some(_) => vec![line],
                None => line
                    .split(|b| matches!(b, b' ' | b'\t'))
                    .filter(|s| !s.is_empty())
                    .collect(),
            };
            Row {
                key: fields.get(index).copied().unwrap_or_default(),
                fields,
            }
        })
        .collect()
}

fn read(path: &PathBuf) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    cli_input::for_each(std::slice::from_ref(path), |input| {
        input.read_to_end(&mut bytes).map(|_| ())
    })?;
    Ok(bytes)
}

impl Args {
    fn compare(&self, a: &[u8], b: &[u8]) -> Ordering {
        if self.ignore_case {
            a.iter()
                .map(u8::to_ascii_lowercase)
                .cmp(b.iter().map(u8::to_ascii_lowercase))
        } else {
            a.cmp(b)
        }
    }

    fn run_join(&self) -> io::Result<()> {
        if self.file1 == Path::new("-") && self.file2 == Path::new("-") {
            return Err(io::Error::other("both input files are standard input"));
        }
        let sep = if self.zero_terminated { 0 } else { b'\n' };
        let delimiter = self.delimiter.as_ref().map(|s| s.as_encoded_bytes());
        if delimiter.is_some_and(|s| s.len() > 1) {
            return Err(io::Error::other("field separator must be one byte"));
        }
        let field_sep = delimiter.and_then(|s| s.first()).copied().unwrap_or(b' ');
        let first_index = self
            .both
            .or(self.left)
            .map_or(0, |n| n.get().saturating_sub(1));
        let second_index = self
            .both
            .or(self.right)
            .map_or(0, |n| n.get().saturating_sub(1));
        let left_data = read(&self.file1)?;
        let right_data = read(&self.file2)?;
        let first = rows(&left_data, sep, delimiter, first_index);
        let second = rows(&right_data, sep, delimiter, second_index);
        let mut out = io::BufWriter::new(io::stdout().lock());
        let mut emit = |key: &[u8], a: Option<&Row<'_>>, b: Option<&Row<'_>>| -> io::Result<()> {
            let replacement = self.empty.as_encoded_bytes();
            out.write_all(if key.is_empty() { replacement } else { key })?;
            for (row, omit) in [(a, first_index), (b, second_index)] {
                if let Some(row) = row {
                    for (index, &field) in row.fields.iter().enumerate() {
                        if index != omit {
                            out.write_all(&[field_sep])?;
                            out.write_all(if field.is_empty() { replacement } else { field })?;
                        }
                    }
                }
            }
            out.write_all(&[sep])
        };
        let keep = |file| self.unpaired.contains(&file) || self.only_unpaired.contains(&file);
        let mut left = first.as_slice();
        let mut right = second.as_slice();
        while let (Some(a), Some(b)) = (left.first(), right.first()) {
            match self.compare(a.key, b.key) {
                Ordering::Less => {
                    if keep(1) {
                        emit(a.key, Some(a), None)?;
                    }
                    left = left.split_first().map_or(&[], |r| r.1);
                }
                Ordering::Greater => {
                    if keep(2) {
                        emit(b.key, None, Some(b))?;
                    }
                    right = right.split_first().map_or(&[], |r| r.1);
                }
                Ordering::Equal => {
                    let (ls, rest_l) =
                        left.split_at(left.partition_point(|r| self.compare(r.key, a.key).is_eq()));
                    let (rs, rest_r) = right
                        .split_at(right.partition_point(|r| self.compare(r.key, b.key).is_eq()));
                    if self.only_unpaired.is_empty() {
                        for l in ls {
                            for r in rs {
                                emit(l.key, Some(l), Some(r))?;
                            }
                        }
                    }
                    left = rest_l;
                    right = rest_r;
                }
            }
        }
        if keep(1) {
            for l in left {
                emit(l.key, Some(l), None)?;
            }
        }
        if keep(2) {
            for r in right {
                emit(r.key, None, Some(r))?;
            }
        }
        out.flush()
    }
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| Args::parse().run_join().map(|()| ExitCode::SUCCESS))
}
