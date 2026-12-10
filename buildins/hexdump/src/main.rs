use clap::Parser;
use cli_schema::Schema;
use std::{
    io::{self, BufRead, Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'C',
        long,
        conflicts_with = "two_bytes_hex",
        help = "Show byte offsets, hexadecimal bytes and ASCII"
    )]
    canonical: bool,
    #[arg(
        short = 'x',
        long,
        help = "Show two-byte native-endian hexadecimal words (the default)"
    )]
    two_bytes_hex: bool,
    #[arg(
        short = 'v',
        long = "no-squeezing",
        help = "Print identical lines in full"
    )]
    verbose: bool,
    #[arg(
        short = 's',
        long,
        default_value_t = 0,
        help = "Skip this many bytes from the start"
    )]
    skip: u64,
    #[arg(
        short = 'n',
        long,
        help = "Display at most this many bytes after skipping"
    )]
    length: Option<u64>,
    #[arg(
        value_name = "FILE",
        help = "Concatenate files in order, reading standard input by default"
    )]
    files: Vec<PathBuf>,
}

fn row(output: &mut impl Write, address: u64, bytes: &[u8], canonical: bool) -> io::Result<()> {
    if canonical {
        write!(output, "{address:08x} ")?;
        for index in 0..16 {
            if index == 8 {
                output.write_all(b" ")?;
            }
            if let Some(byte) = bytes.get(index) {
                write!(output, " {byte:02x}")?;
            } else {
                output.write_all(b"   ")?;
            }
        }
        output.write_all(b"  |")?;
        for &byte in bytes {
            output.write_all(&[if byte == b' ' || byte.is_ascii_graphic() {
                byte
            } else {
                b'.'
            }])?;
        }
        output.write_all(b"|\n")
    } else {
        write!(output, "{address:07x}")?;
        for chunk in bytes.chunks(2) {
            let word = match chunk {
                [first, second] => [*first, *second],
                [first] => [*first, 0],
                _ => continue,
            };
            write!(output, " {:04x}", u16::from_ne_bytes(word))?;
        }
        for _ in bytes.len().div_ceil(2)..8 {
            output.write_all(b"     ")?;
        }
        output.write_all(b"\n")
    }
}

fn dump(args: &Args, output: &mut impl Write) -> io::Result<ExitCode> {
    let mut skip = args.skip;
    let mut remaining = args.length.unwrap_or(u64::MAX);
    let mut address = 0_u64;
    let mut pending = Vec::with_capacity(16);
    let mut previous = Vec::with_capacity(16);
    let mut squeezed = false;
    let mut status = ExitCode::SUCCESS;
    let mut inputs = cli_input::named_inputs(&args.files);
    while remaining > 0 {
        let Some((name, input)) = inputs.next() else {
            break;
        };
        let mut reader = match input {
            Ok(reader) => reader,
            Err(error) => {
                eprintln!(
                    "hexdump: {}: {error}",
                    name.unwrap_or_else(|| Path::new("-")).display()
                );
                status = ExitCode::FAILURE;
                continue;
            }
        };
        if skip > 0 {
            let skipped = io::copy(&mut reader.by_ref().take(skip), &mut io::sink())?;
            skip = skip.saturating_sub(skipped);
            address = address.saturating_add(skipped);
        }
        while remaining > 0 {
            let bytes = reader.fill_buf()?;
            if bytes.is_empty() {
                break;
            }
            let size = bytes
                .len()
                .min(16_usize.saturating_sub(pending.len()))
                .min(usize::try_from(remaining).unwrap_or(usize::MAX));
            if let Some(chunk) = bytes.get(..size) {
                pending.extend_from_slice(chunk);
            }
            reader.consume(size);
            remaining = remaining.saturating_sub(u64::try_from(size).map_err(io::Error::other)?);
            if pending.len() == 16 {
                if args.verbose || previous != pending {
                    row(output, address, &pending, args.canonical)?;
                    squeezed = false;
                } else if !squeezed {
                    output.write_all(b"*\n")?;
                    squeezed = true;
                }
                std::mem::swap(&mut previous, &mut pending);
                pending.clear();
                address = address.saturating_add(16);
            }
        }
    }
    if !pending.is_empty() {
        row(output, address, &pending, args.canonical)?;
        address = address.saturating_add(u64::try_from(pending.len()).map_err(io::Error::other)?);
    }
    if address > 0 {
        let width = if args.canonical { 8 } else { 7 };
        writeln!(output, "{address:0width$x}")?;
    }
    Ok(status)
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let mut output = io::BufWriter::new(io::stdout().lock());
        let status = dump(&Args::parse(), &mut output)?;
        output.flush()?;
        Ok(status)
    })
}
