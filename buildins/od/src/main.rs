use clap::{Parser, ValueEnum};
use cli_schema::Schema;
use std::{
    fs::File,
    io::{self, BufReader, Read, Write},
    num::NonZeroUsize,
    path::{Path, PathBuf},
    process::ExitCode,
};

mod format;
use format::Format;

#[derive(Clone, Copy, ValueEnum)]
enum Radix {
    D,
    O,
    X,
    N,
}

impl Radix {
    fn write(self, offset: u64, out: &mut impl Write) -> io::Result<()> {
        match self {
            Self::D => write!(out, "{offset:07}"),
            Self::O => write!(out, "{offset:07o}"),
            Self::X => write!(out, "{offset:06x}"),
            Self::N => Ok(()),
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum Endian {
    Little,
    Big,
}

fn bytes(text: &str) -> Result<u64, &'static str> {
    let input = text.strip_prefix('+').unwrap_or(text);
    let hex = input
        .strip_prefix("0x")
        .or_else(|| input.strip_prefix("0X"));
    let (input, radix) = hex.map_or_else(
        || (input, if input.starts_with('0') { 8 } else { 10 }),
        |digits| (digits, 16),
    );
    let (number, suffix) = input.split_at(
        input
            .bytes()
            .take_while(|byte| {
                if radix == 16 {
                    byte.is_ascii_hexdigit()
                } else {
                    byte.is_ascii_digit()
                }
            })
            .count(),
    );
    let factor = match suffix {
        "" => 1,
        "b" => 512,
        "KiB" | "K" => 1024,
        "MiB" | "M" => 1_048_576,
        "GiB" | "G" => 1_073_741_824,
        "KB" => 1000,
        "MB" => 1_000_000,
        "GB" => 1_000_000_000,
        _ => return Err("unsupported byte multiplier"),
    };
    u64::from_str_radix(number, radix)
        .ok()
        .and_then(|v| v.checked_mul(factor))
        .ok_or("invalid byte count")
}

#[derive(clap::Args)]
#[group(multiple = false)]
struct OutputFormat {
    #[arg(
        short = 't',
        long = "format",
        value_name = "TYPE",
        help = "One of a, c, d, o, u or x, with an integer size and optional z trailer"
    )]
    kind: Option<Format>,
    #[arg(short = 'b', help = "Display octal bytes")]
    bytes: bool,
    #[arg(short = 'c', help = "Display characters and escape sequences")]
    chars: bool,
    #[arg(short = 'x', help = "Display hexadecimal two-byte words")]
    hex: bool,
}

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[command(flatten)]
    format: OutputFormat,
    #[arg(
        short = 'A',
        long = "address-radix",
        value_enum,
        default_value = "o",
        help = "Use decimal, octal, hex or omitted addresses"
    )]
    radix: Radix,
    #[arg(short='j', long="skip-bytes", value_parser=bytes, default_value="0", help="Skip this many bytes across all inputs")]
    skip: u64,
    #[arg(short='N', long="read-bytes", value_parser=bytes, help="Read at most this many bytes after skipping")]
    count: Option<u64>,
    #[arg(short='w', long="width", num_args=0..=1, default_missing_value="32", value_name="BYTES", help="Bytes per line, normally 16, or 32 with a bare flag")]
    width: Option<NonZeroUsize>,
    #[arg(
        long,
        value_enum,
        help = "Decode words using big or little endian byte order"
    )]
    endian: Option<Endian>,
    #[arg(
        short = 'v',
        long = "output-duplicates",
        help = "Show repeated rows in full"
    )]
    verbose: bool,
    #[arg(
        value_name = "FILE",
        help = "Concatenated input files, with - for stdin"
    )]
    files: Vec<PathBuf>,
}

struct Inputs {
    files: std::vec::IntoIter<PathBuf>,
    current: Option<(PathBuf, Box<dyn Read>)>,
    failed: bool,
}

impl Inputs {
    fn open(&mut self) -> bool {
        for path in self.files.by_ref() {
            let reader: Box<dyn Read> = if path == Path::new("-") {
                Box::new(io::stdin())
            } else {
                match File::open(&path) {
                    Ok(file) => Box::new(file),
                    Err(error) => {
                        eprintln!("od: {}: {error}", path.display());
                        self.failed = true;
                        continue;
                    }
                }
            };
            self.current = Some((path, reader));
            return true;
        }
        false
    }
}

impl Read for Inputs {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            if let Some((path, reader)) = &mut self.current {
                match reader.read(buf) {
                    Ok(0) => {}
                    Ok(len) => return Ok(len),
                    Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                    Err(err) => {
                        eprintln!("od: {}: {err}", path.display());
                        self.failed = true;
                    }
                }
            }
            self.current = None;
            if !self.open() {
                return Ok(0);
            }
        }
    }
}

fn dump(args: Args) -> io::Result<ExitCode> {
    let format = args.format.kind.map_or_else(
        || {
            let kind = if args.format.bytes {
                "o1"
            } else if args.format.chars {
                "c"
            } else if args.format.hex {
                "x2"
            } else {
                "o2"
            };
            kind.parse().map_err(io::Error::other)
        },
        Ok,
    )?;
    let mut width = args.width.map_or(16, NonZeroUsize::get);
    if !width.is_multiple_of(format.size) {
        eprintln!(
            "od: warning: invalid width {width}; using {} instead",
            format.size
        );
        width = format.size;
    }
    let big = matches!(args.endian, Some(Endian::Big))
        || (args.endian.is_none() && cfg!(target_endian = "big"));
    let files = if args.files.is_empty() {
        vec![PathBuf::from("-")]
    } else {
        args.files
    };
    let mut input = Inputs {
        files: files.into_iter(),
        current: None,
        failed: false,
    };
    if !input.open() {
        return Ok(ExitCode::FAILURE);
    }
    let skipped = io::copy(&mut input.by_ref().take(args.skip), &mut io::sink())?;
    if skipped != args.skip {
        eprintln!("od: cannot skip past end of combined input");
        return Ok(ExitCode::FAILURE);
    }
    let mut reader = BufReader::new(input.by_ref().take(args.count.unwrap_or(u64::MAX)));
    let mut out = io::BufWriter::new(io::stdout().lock());
    let mut address = skipped;
    let mut row = Vec::new();
    let mut previous = Vec::new();
    let mut suppressed = false;
    loop {
        row.clear();
        let length = reader
            .by_ref()
            .take(u64::try_from(width).unwrap_or(u64::MAX))
            .read_to_end(&mut row)?;
        if length == 0 {
            break;
        }
        if row == previous && !args.verbose {
            if !suppressed {
                out.write_all(b"*\n")?;
            }
            suppressed = true;
        } else {
            args.radix.write(address, &mut out)?;
            format.row(&row, width, big, &mut out)?;
            suppressed = false;
        }
        std::mem::swap(&mut row, &mut previous);
        address = address.saturating_add(u64::try_from(length).unwrap_or(u64::MAX));
    }
    if !matches!(args.radix, Radix::N) {
        args.radix.write(address, &mut out)?;
        out.write_all(b"\n")?;
    }
    out.flush()?;
    Ok(ExitCode::from(u8::from(input.failed)))
}

fn parse_args() -> Args {
    let mut operands = false;
    Args::parse_from(std::env::args_os().map(|arg| {
        operands |= arg == "--";
        if !operands && (arg == "-w" || arg == "--width") {
            "--width=32".into()
        } else {
            arg
        }
    }))
}

fn main() -> ExitCode {
    Args::run(|| match dump(parse_args()) {
        Ok(code) => code,
        Err(err) if err.kind() == io::ErrorKind::BrokenPipe => ExitCode::from(141),
        Err(err) => {
            eprintln!("od: {err}");
            ExitCode::FAILURE
        }
    })
}
