use std::{
    ffi::OsString,
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom, Write},
    os::unix::ffi::OsStringExt,
    path::PathBuf,
};

pub const MAGIC: &[u8; 8] = b"!<arch>\n";

pub struct Entry {
    pub name: PathBuf,
    pub offset: u64,
    pub size: u64,
    pub mode: u32,
}

pub struct Archive {
    pub file: BufReader<File>,
    pub entries: Vec<Entry>,
    pub indexed: bool,
}

fn integer(bytes: &[u8], radix: u32) -> io::Result<u64> {
    let data = bytes.trim_ascii();
    if data.is_empty() || !data.iter().all(u8::is_ascii_digit) {
        return Err(io::Error::other("invalid integer in archive"));
    }
    u64::from_str_radix(std::str::from_utf8(data).map_err(io::Error::other)?, radix)
        .map_err(io::Error::other)
}

fn end(offset: u64, size: u64, limit: u64) -> io::Result<u64> {
    offset
        .checked_add(size)
        .filter(|v| *v <= limit)
        .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "truncated archive"))
}

fn metadata_bytes(input: &mut impl Read, size: u64, limit: u64) -> io::Result<Vec<u8>> {
    if size > limit {
        return Err(io::Error::other("archive name table exceeds limit"));
    }
    let mut result = vec![0; usize::try_from(size).map_err(io::Error::other)?];
    input.read_exact(&mut result)?;
    Ok(result)
}

impl Archive {
    pub fn read(file: File) -> io::Result<Self> {
        let limit = file.metadata()?.len();
        let mut file = BufReader::new(file);
        let mut magic = [0; 8];
        file.read_exact(&mut magic)?;
        if &magic != MAGIC {
            return Err(io::Error::other("expected an ar archive"));
        }
        let mut cursor = 8;
        let mut table = Vec::new();
        let mut entries = Vec::new();
        let mut indexed = false;
        while cursor < limit {
            let mut header = [0; 60];
            file.read_exact(&mut header)?;
            if header.get(58..) != Some(b"`\n") {
                return Err(io::Error::other("invalid ar header"));
            }
            let field = |range: std::ops::Range<usize>| {
                header
                    .get(range)
                    .ok_or_else(|| io::Error::other("invalid ar field"))
            };
            let size = integer(field(48..58)?, 10)?;
            let mut offset = end(cursor, 60, limit)?;
            let next = end(offset, size, limit)?;
            cursor = end(next, size % 2, limit)?;
            let mut name = field(0..16)?.trim_ascii_end().to_vec();
            match name.as_slice() {
                b"//" => {
                    table = metadata_bytes(&mut file, size, 16 * 1024 * 1024)?;
                }
                b"/" | b"/SYM64/" => indexed = true,
                _ => {
                    if let Some(len) = name.strip_prefix(b"#1/") {
                        let length = integer(len, 10)?;
                        offset = end(offset, length, next)?;
                        name = metadata_bytes(&mut file, length, 65_536)?;
                        while name.last() == Some(&0) {
                            name.pop();
                        }
                    } else if let Some(index) = name.strip_prefix(b"/") {
                        let start =
                            usize::try_from(integer(index, 10)?).map_err(io::Error::other)?;
                        let suffix = table
                            .get(start..)
                            .ok_or_else(|| io::Error::other("invalid GNU name offset"))?;
                        let len = suffix
                            .iter()
                            .position(|b| *b == b'\n' || *b == 0)
                            .ok_or_else(|| io::Error::other("unterminated GNU archive name"))?;
                        let raw = suffix
                            .get(..len)
                            .ok_or_else(|| io::Error::other("invalid name length"))?;
                        name = raw.strip_suffix(b"/").unwrap_or(raw).to_vec();
                    } else if name.last() == Some(&b'/') {
                        name.pop();
                    }
                    if matches!(
                        name.as_slice(),
                        b"__.SYMDEF"
                            | b"__.SYMDEF SORTED"
                            | b"__.SYMDEF_64"
                            | b"__.SYMDEF_64 SORTED"
                    ) {
                        indexed = true;
                    } else {
                        if name.is_empty() || name.contains(&0) {
                            return Err(io::Error::other("invalid archive name"));
                        }
                        let mode =
                            u32::try_from(integer(field(40..48)?, 8)?).map_err(io::Error::other)?;
                        entries.push(Entry {
                            name: PathBuf::from(OsString::from_vec(name)),
                            offset,
                            size: next.saturating_sub(offset),
                            mode,
                        });
                    }
                }
            }
            file.seek(SeekFrom::Start(cursor))?;
        }
        Ok(Self {
            file,
            entries,
            indexed,
        })
    }
}

pub fn contents(
    src: &mut (impl Read + Seek),
    entry: &Entry,
    out: &mut dyn Write,
) -> io::Result<()> {
    src.seek(SeekFrom::Start(entry.offset))?;
    if io::copy(&mut src.take(entry.size), out)? != entry.size {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "short ar member",
        ));
    }
    Ok(())
}

pub fn append(
    out: &mut impl Write,
    name: &[u8],
    mode: u32,
    size: u64,
    data: impl FnOnce(&mut dyn Write) -> io::Result<()>,
) -> io::Result<()> {
    if name.is_empty() || name.len() > 65_536 || name.contains(&0) {
        return Err(io::Error::other("invalid ar member name"));
    }
    let extended = name.len() > 15
        || name
            .iter()
            .any(|b| b.is_ascii_whitespace() || matches!(*b, b'/' | b'#'));
    let len = if extended { name.len() } else { 0 };
    let encoded = size
        .checked_add(u64::try_from(len).map_err(io::Error::other)?)
        .filter(|v| *v <= 9_999_999_999)
        .ok_or_else(|| io::Error::other("member too large"))?;
    let mut id = [b' '; 16];
    let field = if extended {
        format!("#1/{len}").into_bytes()
    } else {
        name.to_vec()
    };
    id.get_mut(..field.len())
        .ok_or_else(|| io::Error::other("ar name too long"))?
        .copy_from_slice(&field);
    out.write_all(&id)?;
    writeln!(
        out,
        "{:<12}{:<6}{:<6}{:<8o}{encoded:<10}`",
        0,
        0,
        0,
        mode & 0o7777
    )?;
    if extended {
        out.write_all(name)?;
    }
    data(out)?;
    if encoded % 2 != 0 {
        out.write_all(b"\n")?;
    }
    Ok(())
}
