use clap::{ArgGroup, Parser};
use cli_schema::Schema;
use object::{
    FileKind, Object, ObjectSymbol, SymbolKind, archive,
    read::archive::{ArchiveFile, ArchiveKind},
};
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    process::ExitCode,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Parser, Schema)]
#[command(version,about,group(ArgGroup::new("timestamp").args(["deterministic","nondeterministic"])))]
struct Args {
    #[arg(
        short = 'D',
        long,
        help = "Write a zero timestamp in the index (default)"
    )]
    deterministic: bool,
    #[arg(short = 'U', long, help = "Timestamp the index with the current time")]
    nondeterministic: bool,
    #[arg(
        required = true,
        value_name = "ARCHIVE",
        help = "GNU ar archives containing ELF object files"
    )]
    archives: Vec<PathBuf>,
}

fn after_old_index(data: &[u8]) -> io::Result<usize> {
    let start = archive::MAGIC.len();
    let Some(head) = data.get(start..start.saturating_add(60)) else {
        if data.len() == start {
            return Ok(start);
        }
        return Err(io::Error::other("truncated ar header"));
    };
    let name = head
        .get(..16)
        .ok_or_else(|| io::Error::other("invalid ar header"))?
        .trim_ascii_end();
    if !matches!(name, b"/" | b"/SYM64/") {
        return Ok(start);
    }
    let size = std::str::from_utf8(
        head.get(48..58)
            .ok_or_else(|| io::Error::other("incomplete ar size"))?,
    )
    .map_err(io::Error::other)?
    .trim()
    .parse::<usize>()
    .map_err(io::Error::other)?;
    start
        .checked_add(60)
        .and_then(|x| x.checked_add(size))
        .and_then(|n| n.checked_add(size % 2))
        .filter(|n| *n <= data.len())
        .ok_or_else(|| io::Error::other("invalid existing archive index"))
}

type Symbols<'a> = Vec<(u64, &'a [u8])>;

fn symbols<'a>(data: &'a [u8], archive: &ArchiveFile<'a>) -> io::Result<Option<Symbols<'a>>> {
    let mut symbols = None;
    for member in archive.members() {
        let member = member.map_err(io::Error::other)?;
        let header = member
            .header()
            .ok_or_else(|| io::Error::other("unsupported ar header"))?;
        if header.name.starts_with(b"#1/") {
            return Err(io::Error::other(
                "BSD extended archive names are unsupported",
            ));
        }
        let body = member.data(data).map_err(io::Error::other)?;
        if !body.starts_with(b"\x7fELF") {
            if FileKind::parse(body).is_ok() || body.starts_with(b"BC\xc0\xde") {
                return Err(io::Error::other("expected ELF object members"));
            }
            continue;
        }
        let object = object::File::parse(body).map_err(io::Error::other)?;
        let table = symbols.get_or_insert_with(Vec::new);
        let offset = member
            .file_range()
            .0
            .checked_sub(60)
            .ok_or_else(|| io::Error::other("invalid ar data offset"))?;
        for sym in object.symbols() {
            if (sym.is_global() || sym.is_weak())
                && !sym.is_undefined()
                && !matches!(sym.kind(), SymbolKind::File | SymbolKind::Section)
            {
                let name = sym.name_bytes().map_err(io::Error::other)?;
                if !name.is_empty() {
                    table.push((offset, name));
                }
            }
        }
    }
    Ok(symbols)
}

fn index(data: &[u8], timestamp: u64, mut out: impl Write) -> io::Result<()> {
    let archive = ArchiveFile::parse(data).map_err(io::Error::other)?;
    if archive.is_thin()
        || !matches!(
            archive.kind(),
            ArchiveKind::Gnu | ArchiveKind::Gnu64 | ArchiveKind::Unknown
        )
    {
        return Err(io::Error::other("expected a regular GNU archive"));
    }
    let start = after_old_index(data)?;
    let payload = data
        .get(start..)
        .ok_or_else(|| io::Error::other("invalid archive tail"))?;
    out.write_all(&archive::MAGIC)?;
    let Some(symbols) = symbols(data, &archive)? else {
        out.write_all(payload)?;
        return out.flush();
    };
    let count = u32::try_from(symbols.len()).map_err(io::Error::other)?;
    let mut length = if symbols.is_empty() { 8usize } else { 4 };
    for (_, name) in &symbols {
        length = length
            .checked_add(5)
            .and_then(|n| n.checked_add(name.len()))
            .ok_or_else(|| io::Error::other("archive index too large"))?;
    }
    let padded = length
        .checked_add(length % 2)
        .ok_or_else(|| io::Error::other("archive index too large"))?;
    if padded > 9_999_999_999 {
        return Err(io::Error::other("archive index exceeds ar header capacity"));
    }
    let new = u64::try_from(
        68usize
            .checked_add(padded)
            .ok_or_else(|| io::Error::other("archive index too large"))?,
    )
    .map_err(io::Error::other)?;
    writeln!(
        out,
        "{:<16}{timestamp:<12}{:<6}{:<6}{:<8}{padded:<10}`",
        "/", 0, 0, 0
    )?;
    out.write_all(&count.to_be_bytes())?;
    if symbols.is_empty() {
        out.write_all(&[0; 4])?;
    }
    let old = u64::try_from(start).map_err(io::Error::other)?;
    for (offset, _) in &symbols {
        let absolute = offset
            .checked_sub(old)
            .and_then(|n| n.checked_add(new))
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| io::Error::other("symbol index requires 64-bit offsets"))?;
        out.write_all(&absolute.to_be_bytes())?;
    }
    for (_, name) in symbols {
        out.write_all(name)?;
        out.write_all(&[0])?;
    }
    if padded != length {
        out.write_all(&[0])?;
    }
    out.write_all(payload)?;
    out.flush()
}

fn update(path: &Path, timestamp: u64) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() {
        return Err(io::Error::other("expected a regular archive file"));
    }
    let data = fs::read(path)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    index(&data, timestamp, io::BufWriter::new(tmp.as_file_mut()))?;
    tmp.as_file().set_permissions(fs::Permissions::from_mode(
        meta.permissions().mode() & 0o777,
    ))?;
    let current = fs::symlink_metadata(path)?;
    if (
        current.ino(),
        current.dev(),
        current.mtime(),
        current.mtime_nsec(),
        current.len(),
    ) != (
        meta.ino(),
        meta.dev(),
        meta.mtime(),
        meta.mtime_nsec(),
        meta.len(),
    ) {
        return Err(io::Error::other("archive changed while indexing"));
    }
    tmp.persist(path)?;
    Ok(())
}

fn run(args: &Args) -> io::Result<bool> {
    let timestamp = if args.nondeterministic {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_secs()
    } else {
        0
    };
    let mut ok = true;
    for path in &args.archives {
        if let Err(error) = update(path, timestamp) {
            eprintln!("ranlib: {}: {error}", path.display());
            ok = false;
        }
    }
    Ok(ok)
}

fn main() -> ExitCode {
    Args::run(|| match run(&Args::parse()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("ranlib: {error}");
            ExitCode::FAILURE
        }
    })
}
