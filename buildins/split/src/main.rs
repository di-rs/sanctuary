use clap::Parser;
use cli_schema::Schema;
use std::{
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, BufRead, Read, Write},
    num::{NonZeroU64, NonZeroUsize},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short,
        long,
        conflicts_with = "bytes",
        help = "Maximum records per output (default 1000)"
    )]
    lines: Option<NonZeroUsize>,
    #[arg(short, long, value_parser = size, value_name = "SIZE", help = "Maximum bytes per output, optionally followed by K, KB, M, MB, etc.")]
    bytes: Option<NonZeroU64>,
    #[arg(
        short = 'a',
        long,
        help = "Use a fixed suffix width (default 2, growing automatically)"
    )]
    suffix_length: Option<NonZeroUsize>,
    #[arg(
        short = 'd',
        long,
        help = "Use digits instead of lowercase letters in suffixes"
    )]
    numeric_suffixes: bool,
    #[arg(
        long,
        default_value = "",
        help = "Append a string after each generated suffix"
    )]
    additional_suffix: OsString,
    #[arg(
        value_name = "FILE",
        default_value = "-",
        help = "Input file, or - for standard input"
    )]
    file: PathBuf,
    #[arg(
        value_name = "PREFIX",
        default_value = "x",
        help = "Output file prefix"
    )]
    prefix: OsString,
}

fn size(source: &str) -> Result<NonZeroU64, String> {
    let offset = source
        .bytes()
        .position(|b| !b.is_ascii_digit())
        .unwrap_or(source.len());
    let (number, suffix) = source.split_at(offset);
    let n = number.parse::<u64>().map_err(|e| e.to_string())?;
    let factor: u64 = match suffix {
        "" => 1,
        "b" => 512,
        _ => {
            let (&prefix, rest) = suffix.as_bytes().split_first().ok_or("missing size unit")?;
            let power = b"KMGTPE"
                .iter()
                .position(|b| b.eq_ignore_ascii_case(&prefix))
                .ok_or("unknown size unit")?
                .saturating_add(1);
            let base: u64 = match rest {
                b"" | b"iB" => 1024,
                b"B" => 1000,
                _ => return Err("invalid size suffix".into()),
            };
            base.checked_pow(u32::try_from(power).map_err(|e| e.to_string())?)
                .ok_or("size overflow")?
        }
    };
    n.checked_mul(factor)
        .and_then(NonZeroU64::new)
        .ok_or_else(|| "size must be positive and fit in 64 bits".into())
}

struct Names<'a> {
    args: &'a Args,
    digits: Vec<u8>,
    pinned: usize,
    exhausted: bool,
}

impl Names<'_> {
    fn next(&mut self) -> io::Result<OsString> {
        if self.exhausted {
            return Err(io::Error::other("output file suffixes exhausted"));
        }
        let start = if self.args.numeric_suffixes {
            b'0'
        } else {
            b'a'
        };
        let last = if self.args.numeric_suffixes {
            b'9'
        } else {
            b'z'
        };
        let mut name = self.args.prefix.clone();
        name.push(std::str::from_utf8(&self.digits).map_err(io::Error::other)?);
        name.push(&self.args.additional_suffix);
        for (index, digit) in self.digits.iter_mut().enumerate().rev() {
            if *digit == last {
                *digit = start;
            } else {
                *digit = digit.saturating_add(1);
                if self.args.suffix_length.is_none() && index == self.pinned && *digit == last {
                    self.pinned = self.pinned.saturating_add(1);
                    self.digits.extend([start, start]);
                }
                return Ok(name);
            }
        }
        self.exhausted = true;
        Ok(name)
    }
}

impl Args {
    fn split(&self, input: &mut dyn BufRead) -> io::Result<()> {
        let source = if self.file == Path::new("-") {
            Path::new("/dev/stdin")
        } else {
            self.file.as_path()
        };
        let original = fs::metadata(source)?;
        let width = self.suffix_length.map_or(2, NonZeroUsize::get);
        if width > 255 || self.additional_suffix.as_encoded_bytes().contains(&b'/') {
            return Err(io::Error::other("invalid output suffix"));
        }
        let mut names = Names {
            args: self,
            digits: vec![if self.numeric_suffixes { b'0' } else { b'a' }; width],
            pinned: 0,
            exhausted: false,
        };
        while !input.fill_buf()?.is_empty() {
            let name = names.next()?;
            let file: File = OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(&name)?;
            let destination = file.metadata()?;
            if (original.dev(), original.ino()) == (destination.dev(), destination.ino()) {
                return Err(io::Error::other("output would overwrite the input"));
            }
            if destination.is_file() {
                file.set_len(0)?;
            }
            let mut out = io::BufWriter::new(file);
            if let Some(bytes) = self.bytes {
                io::copy(&mut (&mut *input).take(bytes.get()), &mut out)?;
            } else {
                let mut remaining = self.lines.map_or(1000, NonZeroUsize::get);
                while remaining > 0 {
                    let bytes = input.fill_buf()?;
                    if bytes.is_empty() {
                        break;
                    }
                    let mut stop = bytes.len();
                    for index in memchr::memchr_iter(b'\n', bytes) {
                        remaining = remaining.saturating_sub(1);
                        if remaining == 0 {
                            stop = index.saturating_add(1);
                            break;
                        }
                    }
                    let (portion, _) = bytes.split_at(stop);
                    out.write_all(portion)?;
                    input.consume(stop);
                }
            }
            out.flush()?;
        }
        Ok(())
    }
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        cli_input::for_each(std::slice::from_ref(&args.file), |input| args.split(input))?;
        Ok(ExitCode::SUCCESS)
    })
}
