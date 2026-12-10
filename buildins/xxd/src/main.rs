use clap::Parser;
use cli_schema::Schema;
use std::{
    ffi::{OsStr, OsString},
    fs::{File, OpenOptions},
    io::{self, BufRead, BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "The established xxd interface uses independent display switches."
)]
struct Args {
    #[arg(short = 'a', long, help = "Collapse consecutive rows of zero bytes")]
    autoskip: bool,
    #[arg(short = 'E', long, help = "Show the text column in EBCDIC")]
    ebcdic: bool,
    #[arg(short = 'p', long = "plain", conflicts_with_all = ["bits", "little", "include"], help = "Use plain hexadecimal")]
    plain: bool,
    #[arg(short = 'r', long, conflicts_with_all = ["little", "include"], help = "Restore bytes from a dump")]
    reverse: bool,
    #[arg(
        short = 'b',
        long,
        conflicts_with = "little",
        help = "Display bits instead of hex digits"
    )]
    bits: bool,
    #[arg(
        short = 'e',
        long,
        conflicts_with = "include",
        help = "Display groups in little-endian order"
    )]
    little: bool,
    #[arg(short = 'i', long, help = "Emit a C array initializer")]
    include: bool,
    #[arg(short = 'C', help = "Capitalize the C array name")]
    capitalize: bool,
    #[arg(short = 'u', long, help = "Use uppercase hex digits")]
    upper: bool,
    #[arg(short = 'd', long, help = "Display offsets in decimal")]
    decimal: bool,
    #[arg(short = 'n', value_name = "NAME", help = "Set the name of the C array")]
    name: Option<String>,
    #[arg(
        short = 'g',
        value_name = "BYTES",
        help = "Bytes per group; zero disables grouping"
    )]
    group: Option<usize>,
    #[arg(short = 'c', value_name = "COLS", help = "Bytes per line")]
    cols: Option<usize>,
    #[arg(short = 'l', value_name = "LEN", value_parser = number, help = "Stop after LEN input bytes")]
    length: Option<u64>,
    #[arg(short = 's', value_name = "SEEK", allow_hyphen_values = true, value_parser = signed, help = "Start at an offset, or offset reverse-mode writes")]
    seek: Option<i64>,
    #[arg(short = 'o', value_name = "OFFSET", value_parser = number, help = "Add OFFSET to displayed addresses")]
    offset: Option<u64>,
    #[arg(value_name = "INFILE", help = "Input file, or - for stdin")]
    input: Option<PathBuf>,
    #[arg(value_name = "OUTFILE", help = "Output file, or - for stdout")]
    output: Option<PathBuf>,
}

fn number(value: &str) -> Result<u64, String> {
    let value = value.strip_prefix('+').unwrap_or(value);
    value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
        .map_or_else(
            || {
                if value.len() > 1 && value.starts_with('0') {
                    u64::from_str_radix(value, 8)
                } else {
                    value.parse::<u64>()
                }
            },
            |hex| u64::from_str_radix(hex, 16),
        )
        .map_err(|e| e.to_string())
}

fn signed(value: &str) -> Result<i64, String> {
    if let Some(value) = value.strip_prefix('-') {
        i64::try_from(number(value)?)
            .map(i64::saturating_neg)
            .map_err(|e| e.to_string())
    } else {
        i64::try_from(number(value)?).map_err(|e| e.to_string())
    }
}

fn aliases(arg: OsString) -> OsString {
    match arg.to_str() {
        Some("-ps" | "-plain" | "-postscript") => "-p".into(),
        Some("-v" | "-version") => "--version".into(),
        _ => arg,
    }
}

fn columns(args: &Args) -> io::Result<usize> {
    let default = if args.plain {
        30
    } else if args.bits {
        6
    } else if args.include {
        12
    } else {
        16
    };
    let count = args.cols.unwrap_or(default);
    if (count > 256 || count == 0) && !args.plain {
        return Err(io::Error::other("column count must be between 1 and 256"));
    }
    if args.little {
        let group = group_size(args, count);
        if !group.is_power_of_two() || !count.is_multiple_of(group.get()) {
            return Err(io::Error::other(
                "little-endian group size must be a power of two that divides the row width",
            ));
        }
    }
    Ok(count)
}

fn group_size(args: &Args, cols: usize) -> std::num::NonZeroUsize {
    let size = match args.group {
        Some(0) => cols,
        Some(n) => n.min(cols),
        None if args.little => 4,
        None if args.bits => 1,
        None => 2,
    };
    std::num::NonZeroUsize::new(size).unwrap_or(std::num::NonZeroUsize::MIN)
}

fn source(args: &Args) -> io::Result<(Box<dyn Read>, u64)> {
    let skip = if args.reverse {
        0
    } else {
        args.seek.unwrap_or(0)
    };
    if let Some(path) = args.input.as_ref().filter(|p| p.as_os_str() != "-") {
        let mut file = File::open(path)?;
        let offset = file.seek(if skip < 0 {
            SeekFrom::End(skip)
        } else {
            SeekFrom::Start(skip.unsigned_abs())
        })?;
        Ok((Box::new(file), offset))
    } else {
        if skip < 0 {
            return Err(io::Error::other(
                "negative input seek requires a seekable file",
            ));
        }
        let mut stream = io::stdin().lock();
        let skipped = io::copy(
            &mut (&mut stream).take(skip.unsigned_abs()),
            &mut io::sink(),
        )?;
        if skipped != skip.unsigned_abs() {
            return Err(io::Error::other("input seek past end of stream"));
        }
        Ok((Box::new(stream), skipped))
    }
}

fn bytes_text(out: &mut Vec<u8>, byte: u8, bits: bool, upper: bool) {
    if bits {
        for shift in (0..8).rev() {
            out.push(b'0' | ((byte >> shift) & 1));
        }
    } else {
        let digit = |nibble: u8| match nibble {
            0..=9 => b'0'.saturating_add(nibble),
            _ => (if upper { b'A' } else { b'a' }).saturating_add(nibble.saturating_sub(10)),
        };
        out.extend_from_slice(&[digit(byte >> 4), digit(byte & 15)]);
    }
}

const EBCDIC: &[u8; 256] = b"................................................................ ...........<(+|&.........!$*);~-/.........,%_>?.........`:#@'=\".abcdefghi.......jklmnopqr^.......stuvwxyz...[...............]..{ABCDEFGHI......}JKLMNOPQR......\\.STUVWXYZ......0123456789......";

fn character(byte: u8, ebcdic: bool) -> u8 {
    if ebcdic {
        EBCDIC.get(usize::from(byte)).copied().unwrap_or(b'.')
    } else if byte.is_ascii_graphic() || byte == b' ' {
        byte
    } else {
        b'.'
    }
}

fn normal(
    args: &Args,
    row: &[u8],
    cols: usize,
    offset: u64,
    out: &mut impl Write,
) -> io::Result<()> {
    let group = group_size(args, cols);
    let mut field = Vec::with_capacity(
        cols.saturating_mul(if args.bits { 10 } else { 4 })
            .saturating_add(32),
    );
    if args.decimal {
        write!(field, "{offset:08}: ")?;
    } else {
        write!(field, "{offset:08x}: ")?;
    }
    for index in 0..cols {
        let position = if args.little {
            index
                .saturating_sub(index % group)
                .saturating_add(group.get().saturating_sub(index % group).saturating_sub(1))
        } else {
            index
        };
        if index != 0 && index.is_multiple_of(group.get()) {
            field.push(b' ');
        }
        if let Some(&byte) = row.get(position) {
            bytes_text(&mut field, byte, args.bits, args.upper);
        } else {
            field.extend_from_slice(if args.bits { b"        " } else { b"  " });
        }
    }
    field.extend_from_slice(b"  ");
    field.extend(row.iter().map(|&byte| character(byte, args.ebcdic)));
    field.push(b'\n');
    out.write_all(&field)
}

fn flush_zeros(
    args: &Args,
    zeros: u64,
    cols: usize,
    offset: u64,
    end: bool,
    out: &mut impl Write,
) -> io::Result<()> {
    let remaining = zeros.saturating_sub(1);
    if remaining == 0 {
        return Ok(());
    }
    let width = u64::try_from(cols).unwrap_or(u64::MAX);
    let print_last = u64::from(end);
    if remaining.saturating_sub(print_last) >= 2 {
        out.write_all(b"*\n")?;
        if end {
            normal(
                args,
                &vec![0; cols],
                cols,
                offset.saturating_sub(width),
                out,
            )?;
        }
    } else {
        let row = vec![0; cols];
        for i in (1..=remaining).rev() {
            normal(
                args,
                &row,
                cols,
                offset.saturating_sub(width.saturating_mul(i)),
                out,
            )?;
        }
    }
    Ok(())
}

fn c_name(args: &Args) -> Option<String> {
    let raw = args
        .name
        .as_deref()
        .map(OsStr::new)
        .or_else(|| args.input.as_deref().map(Path::as_os_str))?;
    if raw == "-" {
        return None;
    }
    let mut name = String::new();
    if raw
        .as_encoded_bytes()
        .first()
        .is_some_and(u8::is_ascii_digit)
    {
        name.push_str("__");
    }
    for &byte in raw.as_encoded_bytes() {
        name.push(if byte.is_ascii_alphanumeric() {
            char::from(if args.capitalize {
                byte.to_ascii_uppercase()
            } else {
                byte
            })
        } else {
            '_'
        });
    }
    Some(name)
}

fn dump(
    args: &Args,
    cols: usize,
    mut input: impl Read,
    out: &mut impl Write,
    mut offset: u64,
) -> io::Result<()> {
    let cap = if args.plain { 8192 } else { cols };
    let mut row = vec![0; cap];
    let mut count = 0_u64;
    let mut column = 0_usize;
    let mut zeros = 0_u64;
    let name = args.include.then(|| c_name(args)).flatten();
    if let Some(ref name) = name {
        writeln!(out, "unsigned char {name}[] = {{")?;
    }
    loop {
        let len = if args.plain {
            input.read(&mut row)?
        } else {
            let mut used = 0;
            while let Some(slice) = row.get_mut(used..).filter(|s| !s.is_empty()) {
                let read = input.read(slice)?;
                if read == 0 {
                    break;
                }
                used = used.saturating_add(read);
            }
            used
        };
        if len == 0 {
            break;
        }
        let bytes = row
            .get(..len)
            .ok_or_else(|| io::Error::other("invalid row"))?;
        if args.plain || args.include {
            let mut text = Vec::new();
            for &byte in bytes {
                if args.include {
                    if count != 0 {
                        text.push(b',');
                    }
                    if column == cols {
                        text.push(b'\n');
                        column = 0;
                    }
                    if column == 0 {
                        text.extend_from_slice(b"  ");
                    } else {
                        text.push(b' ');
                    }
                    text.extend_from_slice(if args.bits {
                        b"0b"
                    } else if args.upper {
                        b"0X"
                    } else {
                        b"0x"
                    });
                }
                bytes_text(&mut text, byte, args.bits, args.upper);
                column = column.saturating_add(1);
                count = count.saturating_add(1);
                if args.plain && cols != 0 && column == cols {
                    text.push(b'\n');
                    column = 0;
                }
            }
            out.write_all(&text)?;
        } else {
            if args.autoskip && bytes.len() == cols && bytes.iter().all(|&b| b == 0) {
                if zeros == 0 {
                    normal(args, bytes, cols, offset, out)?;
                }
                zeros = zeros.saturating_add(1);
            } else {
                flush_zeros(args, zeros, cols, offset, false, out)?;
                zeros = 0;
                normal(args, bytes, cols, offset, out)?;
            }
            offset = offset.saturating_add(u64::try_from(len).unwrap_or(u64::MAX));
        }
    }
    flush_zeros(args, zeros, cols, offset, true, out)?;
    if (args.plain || args.include) && (column != 0 || args.plain && cols == 0) {
        out.write_all(b"\n")?;
    }
    if let Some(name) = name {
        writeln!(
            out,
            "}};\nunsigned int {name}_{} = {count};",
            if args.capitalize { "LEN" } else { "len" }
        )?;
    }
    Ok(())
}

enum Destination {
    File(BufWriter<File>),
    Stdout(BufWriter<io::StdoutLock<'static>>),
}

impl Write for Destination {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        match self {
            Self::File(f) => f.write(data),
            Self::Stdout(out) => out.write(data),
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::File(f) => f.flush(),
            Self::Stdout(out) => out.flush(),
        }
    }
}

fn digit(b: u8) -> Option<u8> {
    u8::try_from(char::from(b).to_digit(16)?).ok()
}

fn move_to(out: &mut Destination, position: u64, target: u64) -> io::Result<()> {
    if target != position {
        match out {
            Destination::File(f) => {
                f.seek(SeekFrom::Start(target))?;
            }
            Destination::Stdout(stream) => {
                let gap = target
                    .checked_sub(position)
                    .ok_or_else(|| io::Error::other("cannot seek backwards on standard output"))?;
                io::copy(&mut io::repeat(0).take(gap), stream)?;
            }
        }
    }
    Ok(())
}

fn restore(
    args: &Args,
    cols: usize,
    mut input: impl BufRead,
    out: &mut Destination,
) -> io::Result<()> {
    let mut buf = Vec::new();
    let mut position = 0_u64;
    if args.plain {
        let mut seek = args.seek;
        let mut nibble = None;
        loop {
            let input_bytes = input.fill_buf()?;
            if input_bytes.is_empty() {
                break;
            }
            for &byte in input_bytes {
                if let Some(next) = digit(byte) {
                    if let Some(first) = nibble.take() {
                        if let Some(start) = seek.take() {
                            let target = u64::try_from(start)
                                .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
                            move_to(out, 0, target)?;
                        }
                        out.write_all(&[(first << 4) | next])?;
                    } else {
                        nibble = Some(next);
                    }
                } else if !byte.is_ascii_whitespace() {
                    nibble = None;
                }
            }
            let consumed = input_bytes.len();
            input.consume(consumed);
        }
        return Ok(());
    }
    let max_line = u64::try_from(cols.saturating_mul(9).saturating_add(64)).unwrap_or(u64::MAX);
    while (&mut input).take(max_line).read_until(b'\n', &mut buf)? != 0 {
        if !buf.ends_with(b"\n") {
            input.skip_until(b'\n')?;
        }
        if let Some(colon) = buf.iter().position(|&b| b == b':') {
            let (address, fields) = buf.split_at(colon);
            let Some(offset) = std::str::from_utf8(address.trim_ascii())
                .ok()
                .and_then(|s| u64::from_str_radix(s, 16).ok())
            else {
                buf.clear();
                continue;
            };
            let target = offset
                .checked_add_signed(args.seek.unwrap_or(0))
                .ok_or_else(|| io::Error::other("invalid reverse offset"))?;
            move_to(out, position, target)?;
            position = target;
            let fields = fields
                .strip_prefix(b":")
                .unwrap_or(fields)
                .trim_ascii_start();
            let digits = fields
                .windows(2)
                .position(|s| s == b"  ")
                .map_or(fields, |end| fields.split_at(end).0);
            let size = if args.bits { 8 } else { 2 };
            let mut value = 0_u8;
            let mut used = 0_u8;
            let mut written = 0_usize;
            for &byte in digits {
                if byte.is_ascii_whitespace() {
                    continue;
                }
                let Some(next) = digit(byte).filter(|d| !args.bits || *d < 2) else {
                    break;
                };
                value = if args.bits {
                    (value << 1) | next
                } else {
                    (value << 4) | next
                };
                used = used.saturating_add(1);
                if used == size {
                    out.write_all(&[value])?;
                    position = position.saturating_add(1);
                    used = 0;
                    value = 0;
                    written = written.saturating_add(1);
                    if written == cols {
                        break;
                    }
                }
            }
        }
        buf.clear();
    }
    Ok(())
}

fn execute(args: &Args) -> io::Result<()> {
    let cols = columns(args)?;
    let (reader, offset) = source(args)?;
    let mut input = BufReader::new(reader.take(if args.reverse {
        u64::MAX
    } else {
        args.length.unwrap_or(u64::MAX)
    }));
    let mut dest = if let Some(path) = args.output.as_deref().filter(|p| *p != Path::new("-")) {
        Destination::File(BufWriter::new(
            OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(!args.reverse)
                .open(path)?,
        ))
    } else {
        Destination::Stdout(BufWriter::new(io::stdout().lock()))
    };
    if args.reverse {
        restore(args, cols, &mut input, &mut dest)?;
    } else {
        dump(
            args,
            cols,
            &mut input,
            &mut dest,
            offset.saturating_add(args.offset.unwrap_or(0)),
        )?;
    }
    dest.flush()
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let mut options = true;
        let args = Args::parse_from(std::env::args_os().map(|arg| {
            if arg == "--" {
                options = false;
            }
            if options { aliases(arg) } else { arg }
        }));
        execute(&args)?;
        Ok(ExitCode::SUCCESS)
    })
}
