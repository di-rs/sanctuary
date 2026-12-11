use clap::{Args, ValueEnum};
use std::{
    fs::{self, File, FileTimes, Metadata, Permissions},
    io::{self, Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::ExitCode,
};
use tempfile::NamedTempFile;

const BOM: &[u8] = b"\xef\xbb\xbf";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    ToUnix,
    FromUnix,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Conversion {
    Ascii,
    Mac,
}

#[derive(Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Independent command-line switches"
)]
pub struct Options {
    #[arg(
        short = 'c',
        long,
        value_enum,
        default_value = "ascii",
        help = "Select DOS or classic Mac line endings"
    )]
    convmode: Conversion,
    #[arg(
        short = 'l',
        long,
        help = "Add an extra newline at each converted line ending"
    )]
    newline: bool,
    #[arg(short = 'b', long, overrides_with_all = ["remove_bom", "add_bom"], help = "Keep an input byte-order mark")]
    keep_bom: bool,
    #[arg(short = 'r', long, overrides_with_all = ["keep_bom", "add_bom"], help = "Remove any input byte-order mark")]
    remove_bom: bool,
    #[arg(short = 'm', long, overrides_with_all = ["keep_bom", "remove_bom"], help = "Add a UTF-8 byte-order mark")]
    add_bom: bool,
    #[arg(
        short = 'n',
        long,
        conflicts_with = "oldfile",
        help = "Read input and output file pairs"
    )]
    newfile: bool,
    #[arg(short = 'o', long, help = "Convert each named file in place (default)")]
    oldfile: bool,
    #[arg(short = 'q', long, help = "Suppress diagnostics")]
    quiet: bool,
    #[arg(short = 'k', long, help = "Preserve input modification times")]
    keepdate: bool,
    #[arg(short = 'f', long, help = "Allow binary control bytes")]
    force: bool,
    #[arg(
        value_name = "FILE",
        help = "Input files, or input/output pairs with -n"
    )]
    files: Vec<PathBuf>,
}

/// The decoder may stop between the two bytes of a unit or between surrogates.
#[derive(Default)]
struct Utf16 {
    little: bool,
    byte: Option<u8>,
    high: Option<u16>,
}

impl Utf16 {
    fn decode(&mut self, input: &[u8], output: &mut Vec<u8>) -> io::Result<()> {
        for &byte in input {
            let Some(first) = self.byte.take() else {
                self.byte = Some(byte);
                continue;
            };
            let unit = if self.little {
                u16::from_le_bytes([first, byte])
            } else {
                u16::from_be_bytes([first, byte])
            };
            if self.high.is_none() && (0xd800..=0xdbff).contains(&unit) {
                self.high = Some(unit);
                continue;
            }
            for ch in char::decode_utf16(self.high.take().into_iter().chain([unit])) {
                let ch = ch.map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
                output.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());
            }
        }
        Ok(())
    }

    fn finish(&self) -> io::Result<()> {
        if self.byte.is_some() || self.high.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "incomplete UTF-16 sequence",
            ));
        }
        Ok(())
    }
}

fn convert_lines(
    direction: Direction,
    options: &Options,
    mut bytes: &[u8],
    end: bool,
    out: &mut Vec<u8>,
) -> usize {
    let target: &[u8] = match (direction, options.convmode) {
        (Direction::ToUnix, _) => b"\n",
        (Direction::FromUnix, Conversion::Ascii) => b"\r\n",
        (Direction::FromUnix, Conversion::Mac) => b"\r",
    };
    while let Some(index) = memchr::memchr2(b'\r', b'\n', bytes) {
        let (text, line) = bytes.split_at(index);
        out.extend_from_slice(text);
        if !end && (line == b"\r" || (direction == Direction::FromUnix && line == b"\r\r")) {
            return line.len();
        }
        if direction == Direction::FromUnix
            && let Some(rest) = line.strip_prefix(b"\r\r\n")
        {
            out.extend_from_slice(if options.convmode == Conversion::Mac {
                b"\r\r\n"
            } else {
                b"\r\r\r\n"
            });
            bytes = rest;
            continue;
        }
        let (used, replacement) = match (direction, line, options.convmode) {
            (Direction::ToUnix, [b'\r', b'\n', ..], mode) => (2, mode == Conversion::Ascii),
            (Direction::ToUnix, [b'\r', ..], mode) => (1, mode == Conversion::Mac),
            (Direction::FromUnix, [b'\r', _, ..], _) => (2, false),
            (Direction::FromUnix, [b'\n', ..], _) => (1, true),
            _ => (1, false),
        };
        let (original, rest) = line.split_at(used);
        if replacement {
            out.extend_from_slice(target);
            if options.newline {
                out.extend_from_slice(target);
            }
        } else {
            out.extend_from_slice(original);
        }
        bytes = rest;
    }
    out.extend_from_slice(bytes);
    0
}

fn convert(
    direction: Direction,
    options: &Options,
    mut input: impl Read,
    mut output: impl Write,
) -> io::Result<bool> {
    let mut prefix = Vec::new();
    input.by_ref().take(1).read_to_end(&mut prefix)?;
    let needed = match prefix.first() {
        Some(0xef) => 2,
        Some(0xff | 0xfe) => 1,
        _ => 0,
    };
    input.by_ref().take(needed).read_to_end(&mut prefix)?;
    let mut utf16 = match prefix.as_slice() {
        b"\xff\xfe" => Some(Utf16 {
            little: true,
            ..Utf16::default()
        }),
        b"\xfe\xff" => Some(Utf16::default()),
        _ => None,
    };
    let had_bom = utf16.is_some() || prefix == BOM;
    if had_bom {
        prefix.clear();
    }
    if options.add_bom
        || (had_bom
            && !options.remove_bom
            && (options.keep_bom || direction == Direction::FromUnix))
    {
        output.write_all(BOM)?;
    }
    let mut input = prefix.as_slice().chain(input);
    let mut block = [0; 8192];
    let mut decoded = Vec::new();
    let mut converted = Vec::new();
    loop {
        let n = match input.read(&mut block) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        let (data, _) = block.split_at(n);
        if let Some(decoder) = &mut utf16 {
            decoder.decode(data, &mut decoded)?;
            if n == 0 {
                decoder.finish()?;
            }
        } else {
            decoded.extend_from_slice(data);
        }
        let binary = if options.force {
            None
        } else {
            decoded
                .iter()
                .position(|b| matches!(b, 0..=8 | 11 | 14..=31))
        };
        if let Some(index) = binary {
            decoded.truncate(index);
        }
        let bad = binary.is_some();
        let remaining = convert_lines(direction, options, &decoded, n == 0 || bad, &mut converted);
        output.write_all(&converted)?;
        output.flush()?;
        if n == 0 || bad {
            return Ok(bad);
        }
        converted.clear();
        decoded.drain(..decoded.len().saturating_sub(remaining));
    }
}

fn publish(
    dest: &Path,
    data: &[u8],
    source: &File,
    before: &Metadata,
    options: &Options,
    mask: u32,
) -> io::Result<()> {
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut tmp = NamedTempFile::new_in(parent)?;
    tmp.write_all(data)?;
    let permissions = Permissions::from_mode(before.mode() & 0o1777 & !mask);
    if options.newfile {
        tmp.as_file().set_permissions(permissions)?;
    } else {
        cli_mode::file_access::copy(source, tmp.as_file(), permissions)?;
    }
    if options.keepdate {
        tmp.as_file().set_times(
            FileTimes::new()
                .set_modified(before.modified()?)
                .set_accessed(before.accessed()?),
        )?;
    }
    if !options.newfile
        && !cli_mode::file_access::same_snapshot(before, &fs::symlink_metadata(dest)?)
    {
        return Err(io::Error::other("input changed during conversion"));
    }
    tmp.persist(dest)?;
    Ok(())
}

fn file(
    direction: Direction,
    options: &Options,
    src: &Path,
    dest: &Path,
    mask: u32,
) -> io::Result<()> {
    let warning = |note: &str| {
        if !options.quiet {
            eprintln!("{}: skipping {}: {note}", direction.name(), src.display());
        }
    };
    if !fs::symlink_metadata(src)?.is_file() {
        warning("not a regular file");
        return Ok(());
    }
    match fs::symlink_metadata(dest) {
        Ok(meta) if !meta.is_file() => {
            warning("output is not a regular file");
            return Ok(());
        }
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let opened = fs::OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
        .open(src)?;
    let meta = opened.metadata()?;
    if !meta.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "input changed during conversion",
        ));
    }
    let mut data = Vec::new();
    let binary = convert(direction, options, &opened, &mut data)?;
    if binary {
        warning("binary data");
        return Ok(());
    }
    publish(dest, &data, &opened, &meta, options, mask)?;
    if !options.quiet {
        eprintln!(
            "{}: converted {} to {}",
            direction.name(),
            src.display(),
            dest.display()
        );
    }
    Ok(())
}

impl Direction {
    const fn name(self) -> &'static str {
        match self {
            Self::ToUnix => "dos2unix",
            Self::FromUnix => "unix2dos",
        }
    }
}

fn execute(direction: Direction, options: &Options) -> io::Result<ExitCode> {
    if options.files.is_empty() {
        let binary = convert(direction, options, io::stdin().lock(), io::stdout().lock())?;
        if binary && !options.quiet {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "binary data in standard input",
            ));
        }
        return Ok(ExitCode::SUCCESS);
    }
    let width = if options.newfile { 2 } else { 1 };
    if !options.files.len().is_multiple_of(width) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "missing output file for -n",
        ));
    }
    let mask = if options.newfile {
        cli_mode::process_mask()
    } else {
        0
    };
    let mut code = ExitCode::SUCCESS;
    for pair in options.files.chunks(width) {
        let Some(src) = pair.first() else { continue };
        let dest = pair.last().unwrap_or(src);
        if let Err(err) = file(direction, options, src, dest, mask) {
            if !options.quiet {
                eprintln!("{}: {}: {err}", direction.name(), src.display());
            }
            code = if err.kind() == io::ErrorKind::NotFound {
                ExitCode::from(2)
            } else {
                ExitCode::FAILURE
            };
        }
    }
    Ok(code)
}

pub fn run(direction: Direction, options: &Options) -> ExitCode {
    match execute(direction, options) {
        Ok(code) => code,
        Err(err) => {
            if !options.quiet {
                eprintln!("{}: {err}", direction.name());
            }
            ExitCode::FAILURE
        }
    }
}
