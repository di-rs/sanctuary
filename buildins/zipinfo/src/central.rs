use std::io::{self, BufReader, Read, Seek, SeekFrom, Take};

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid or unsupported ZIP central directory",
    )
}

fn bytes<const N: usize>(data: &[u8], offset: usize) -> io::Result<[u8; N]> {
    data.get(offset..offset.saturating_add(N))
        .and_then(|v| v.try_into().ok())
        .ok_or_else(invalid)
}

fn word(data: &[u8], offset: usize) -> io::Result<u16> {
    Ok(u16::from_le_bytes(bytes(data, offset)?))
}

fn dword(data: &[u8], offset: usize) -> io::Result<u32> {
    Ok(u32::from_le_bytes(bytes(data, offset)?))
}

pub struct Directory<R> {
    reader: BufReader<Take<R>>,
    pub count: u16,
    pub size: u64,
}

impl<R: Read + Seek> Directory<R> {
    pub fn open(mut reader: R) -> io::Result<Self> {
        let size = reader.seek(SeekFrom::End(0))?;
        let tail_pos = size.saturating_sub(65_557);
        reader.seek(SeekFrom::Start(tail_pos))?;
        let mut tail = Vec::new();
        reader.by_ref().take(65_557).read_to_end(&mut tail)?;
        let footer = tail
            .windows(22)
            .enumerate()
            .rev()
            .find_map(|(offset, header)| {
                let comment = word(header, 20).ok()?;
                (header.starts_with(b"PK\x05\x06")
                    && offset
                        .saturating_add(22)
                        .saturating_add(usize::from(comment))
                        == tail.len())
                .then_some((offset, header))
            })
            .ok_or_else(invalid)?;
        let (offset, footer) = footer;
        let count = word(footer, 10)?;
        if dword(footer, 4)? != 0 || word(footer, 8)? != count || count == u16::MAX {
            return Err(invalid());
        }
        let len = u64::from(dword(footer, 12)?);
        let start = u64::from(dword(footer, 16)?);
        let footer_pos = tail_pos.saturating_add(u64::try_from(offset).map_err(io::Error::other)?);
        if start.checked_add(len) != Some(footer_pos) {
            return Err(invalid());
        }
        reader.seek(SeekFrom::Start(start))?;
        Ok(Self {
            reader: BufReader::new(reader.take(len)),
            count,
            size,
        })
    }

    pub fn next(&mut self) -> io::Result<Entry> {
        let mut header = [0; 46];
        self.reader.read_exact(&mut header)?;
        if !header.starts_with(b"PK\x01\x02") || word(&header, 34)? != 0 {
            return Err(invalid());
        }
        let compressed = dword(&header, 20)?;
        let size = dword(&header, 24)?;
        if [compressed, size, dword(&header, 42)?].contains(&u32::MAX) {
            return Err(invalid());
        }
        let mut name = vec![0; usize::from(word(&header, 28)?)];
        self.reader.read_exact(&mut name)?;
        let extra = word(&header, 30)?;
        let other = u64::from(extra).saturating_add(u64::from(word(&header, 32)?));
        if io::copy(&mut self.reader.by_ref().take(other), &mut io::sink())? != other {
            return Err(invalid());
        }
        Ok(Entry {
            name,
            size,
            compressed,
            extra,
            creator: word(&header, 4)?,
            flags: word(&header, 8)?,
            method: word(&header, 10)?,
            time: word(&header, 12)?,
            date: word(&header, 14)?,
            text: word(&header, 36)? & 1 != 0,
            mode: dword(&header, 38)?,
        })
    }
}

pub struct Entry {
    pub name: Vec<u8>,
    pub size: u32,
    pub compressed: u32,
    pub extra: u16,
    pub creator: u16,
    pub flags: u16,
    pub method: u16,
    pub time: u16,
    pub date: u16,
    pub text: bool,
    pub mode: u32,
}
