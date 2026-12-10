use clap::Parser;
use cli_schema::Schema;
use rustix::fs::OFlags;
use std::{
    fs, io,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short = 'c', long, help = "Skip files that do not exist")]
    no_create: bool,
    #[arg(
        short = 'o',
        long,
        requires = "size",
        help = "Measure SIZE in the file's I/O blocks"
    )]
    io_blocks: bool,
    #[arg(
        short = 'r',
        long,
        value_name = "FILE",
        required_unless_present = "size",
        help = "Use FILE's length as the starting size"
    )]
    reference: Option<PathBuf>,
    #[arg(
        short = 's',
        long,
        value_name = "SIZE",
        allow_hyphen_values = true,
        required_unless_present = "reference",
        help = "Set size, or adjust with +, -, <, >, / or %"
    )]
    size: Option<String>,
    #[arg(required = true, value_name = "FILE")]
    files: Vec<PathBuf>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Set,
    Add,
    Subtract,
    AtMost,
    AtLeast,
    RoundDown,
    RoundUp,
}

#[derive(Clone, Copy)]
struct Size {
    mode: Mode,
    bytes: u64,
}

impl Size {
    fn parse(value: &str) -> Option<Self> {
        let value = value.trim_start();
        let (mode, number) = match value.as_bytes().first()? {
            b'+' => (Mode::Add, value.strip_prefix('+')?),
            b'-' => (Mode::Subtract, value.strip_prefix('-')?),
            b'<' => (Mode::AtMost, value.strip_prefix('<')?),
            b'>' => (Mode::AtLeast, value.strip_prefix('>')?),
            b'/' => (Mode::RoundDown, value.strip_prefix('/')?),
            b'%' => (Mode::RoundUp, value.strip_prefix('%')?),
            _ => (Mode::Set, value),
        };
        if number.is_empty() {
            return None;
        }
        let (digits, suffix) = number.split_at(
            number
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(number.len()),
        );
        if digits.is_empty() && matches!(mode, Mode::Add | Mode::Subtract) {
            return None;
        }
        let mut bytes = if digits.is_empty() {
            1
        } else {
            digits.parse::<u64>().ok()?
        };
        if !suffix.is_empty() {
            let mut chars = suffix.chars();
            let unit = chars.next()?.to_ascii_uppercase();
            let power = "KMGTPEZYRQ".find(unit)?.checked_add(1)?;
            let radix = match chars.as_str() {
                "" | "iB" => 1024,
                "B" => 1000,
                _ => return None,
            };
            for _ in 0..power {
                bytes = bytes.checked_mul(radix)?;
            }
        }
        if i64::try_from(bytes).is_err()
            || (bytes == 0 && matches!(mode, Mode::RoundDown | Mode::RoundUp))
        {
            return None;
        }
        Some(Self { mode, bytes })
    }

    fn length(self, base: u64, block: u64) -> Option<u64> {
        let bytes = self.bytes.checked_mul(block)?;
        let result = match self.mode {
            Mode::Set => bytes,
            Mode::Add => base.checked_add(bytes)?,
            Mode::Subtract => base.saturating_sub(bytes),
            Mode::AtMost => base.min(bytes),
            Mode::AtLeast => base.max(bytes),
            Mode::RoundDown => base.checked_sub(base.checked_rem(bytes)?)?,
            Mode::RoundUp => base.checked_next_multiple_of(bytes)?,
        };
        i64::try_from(result).ok().map(|_| result)
    }
}

fn resize(path: &Path, args: &Args, reference: Option<u64>, size: Option<Size>) -> io::Result<()> {
    let flags = i32::try_from(OFlags::NONBLOCK.bits()).map_err(io::Error::other)?;
    let file = match fs::OpenOptions::new()
        .write(true)
        .truncate(false)
        .create(!args.no_create)
        .custom_flags(flags)
        .open(path)
    {
        Ok(file) => file,
        Err(error) if args.no_create && error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    let length = if let Some(size) = size {
        if size.mode == Mode::Set && !args.io_blocks {
            size.bytes
        } else {
            let meta = file.metadata()?;
            size.length(
                reference.unwrap_or(meta.len()),
                if args.io_blocks { meta.blksize() } else { 1 },
            )
            .ok_or_else(|| io::Error::other("size exceeds file length limits"))?
        }
    } else {
        reference.ok_or_else(|| io::Error::other("missing file size"))?
    };
    file.set_len(length)
}

fn main() -> ExitCode {
    Args::run(|| {
        let args = Args::parse();
        let size = if let Some(value) = args.size.as_deref() {
            let Some(size) = Size::parse(value) else {
                eprintln!("truncate: invalid size {value:?}");
                return ExitCode::FAILURE;
            };
            Some(size)
        } else {
            None
        };
        if args.reference.is_some() && size.is_some_and(|s| s.mode == Mode::Set) {
            eprintln!("truncate: --reference requires a relative --size");
            return ExitCode::FAILURE;
        }
        let reference = match args.reference.as_deref() {
            Some(reference) => match fs::metadata(reference) {
                Ok(metadata) => Some(metadata.len()),
                Err(error) => {
                    eprintln!("truncate: {}: {error}", reference.display());
                    return ExitCode::FAILURE;
                }
            },
            None => None,
        };
        let mut status = ExitCode::SUCCESS;
        for path in &args.files {
            if let Err(error) = resize(path, &args, reference, size) {
                eprintln!("truncate: {}: {error}", path.display());
                status = ExitCode::FAILURE;
            }
        }
        status
    })
}
