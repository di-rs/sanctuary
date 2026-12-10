use clap::{Args, ValueEnum};
use nix::unistd::{Gid, Uid, fchown};
use std::{
    borrow::Cow,
    fs::{self, FileTimes, Metadata, Permissions},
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

fn decode(input: &[u8]) -> io::Result<(bool, Cow<'_, [u8]>)> {
    let (bytes, little) = if let Some(bytes) = input.strip_prefix(b"\xff\xfe") {
        (bytes, true)
    } else if let Some(bytes) = input.strip_prefix(b"\xfe\xff") {
        (bytes, false)
    } else if let Some(bytes) = input.strip_prefix(BOM) {
        return Ok((true, Cow::Borrowed(bytes)));
    } else {
        return Ok((false, Cow::Borrowed(input)));
    };
    if !bytes.len().is_multiple_of(2) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "incomplete UTF-16 code unit",
        ));
    }
    let units = bytes.as_chunks::<2>().0.iter().map(|pair| {
        if little {
            u16::from_le_bytes(*pair)
        } else {
            u16::from_be_bytes(*pair)
        }
    });
    let decoded: String = char::decode_utf16(units)
        .collect::<Result<_, _>>()
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok((true, Cow::Owned(decoded.into_bytes())))
}

fn convert(direction: Direction, options: &Options, input: &[u8]) -> io::Result<(Vec<u8>, bool)> {
    let (had_bom, decoded) = decode(input)?;
    let bad = if options.force {
        None
    } else {
        decoded
            .iter()
            .position(|b| matches!(b, 0..=8 | 11 | 14..=31))
    };
    let mut bytes = bad.and_then(|n| decoded.get(..n)).unwrap_or(&decoded);
    let mut out = Vec::with_capacity(bytes.len().saturating_add(bytes.len() / 8));
    if options.add_bom
        || (had_bom
            && !options.remove_bom
            && (options.keep_bom || direction == Direction::FromUnix))
    {
        out.extend_from_slice(BOM);
    }
    let target: &[u8] = match (direction, options.convmode) {
        (Direction::ToUnix, _) => b"\n",
        (Direction::FromUnix, Conversion::Ascii) => b"\r\n",
        (Direction::FromUnix, Conversion::Mac) => b"\r",
    };
    while let Some(index) = memchr::memchr2(b'\r', b'\n', bytes) {
        let (text, line) = bytes.split_at(index);
        out.extend_from_slice(text);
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
    Ok((out, bad.is_some()))
}

fn publish(
    dest: &Path,
    data: &[u8],
    source: &Metadata,
    options: &Options,
    mask: u32,
) -> io::Result<()> {
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut tmp = NamedTempFile::new_in(parent)?;
    tmp.write_all(data)?;
    if !options.newfile {
        let meta = tmp.as_file().metadata()?;
        if (meta.uid(), meta.gid()) != (source.uid(), source.gid()) {
            fchown(
                tmp.as_file(),
                Some(Uid::from_raw(source.uid())),
                Some(Gid::from_raw(source.gid())),
            )?;
        }
    }
    tmp.as_file()
        .set_permissions(Permissions::from_mode(source.mode() & 0o1777 & !mask))?;
    if options.keepdate {
        tmp.as_file().set_times(
            FileTimes::new()
                .set_modified(source.modified()?)
                .set_accessed(source.accessed()?),
        )?;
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
    let mut opened = fs::OpenOptions::new()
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
    let mut input = Vec::new();
    opened.read_to_end(&mut input)?;
    let (data, binary) = convert(direction, options, &input)?;
    if binary {
        warning("binary data");
        return Ok(());
    }
    publish(dest, &data, &meta, options, mask)?;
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
        let mut input = Vec::new();
        io::stdin().lock().read_to_end(&mut input)?;
        let (data, binary) = convert(direction, options, &input)?;
        io::stdout().lock().write_all(&data)?;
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
