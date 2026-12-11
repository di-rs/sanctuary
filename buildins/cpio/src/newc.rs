use std::{
    ffi::OsString,
    io::{self, Read, Write},
    os::unix::ffi::OsStringExt,
    path::{Path, PathBuf},
};

pub fn zeroes(writer: &mut impl Write, count: u64) -> io::Result<()> {
    io::copy(&mut io::repeat(0).take(count), writer).map(|_| ())
}

pub fn skip(reader: &mut impl Read, count: u64) -> io::Result<()> {
    if io::copy(&mut reader.take(count), &mut io::sink())? != count {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "truncated archive padding",
        ));
    }
    Ok(())
}

#[derive(Default)]
pub struct Header {
    pub inode: u32,
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
    pub mtime: u32,
    pub size: u32,
}

impl Header {
    pub fn write(&self, out: &mut impl Write, path: &Path, mut data: impl Read) -> io::Result<u64> {
        let name = path.as_os_str().as_encoded_bytes();
        let len = u32::try_from(name.len().saturating_add(1)).map_err(io::Error::other)?;
        out.write_all(b"070701")?;
        for field in [
            self.inode, self.mode, self.uid, self.gid, 1, self.mtime, self.size, 0, 0, 0, 0, len, 0,
        ] {
            write!(out, "{field:08x}")?;
        }
        out.write_all(name)?;
        let header = u64::from(len).saturating_add(110);
        let header_pad = header.wrapping_neg() & 3;
        zeroes(out, header_pad.saturating_add(1))?;
        copy_data(&mut data, out, self.size, None)?;
        let padding = u64::from(self.size).wrapping_neg() & 3;
        zeroes(out, padding)?;
        Ok(header
            .saturating_add(header_pad)
            .saturating_add(u64::from(self.size))
            .saturating_add(padding))
    }
}

pub struct Record {
    pub mode: u32,
    pub links: u32,
    pub size: u32,
    pub checksum: Option<u32>,
    pub path: PathBuf,
    pub encoded_size: u64,
}

impl Record {
    pub fn read(input: &mut impl Read) -> io::Result<Self> {
        let mut magic = [0; 6];
        input.read_exact(&mut magic)?;
        let crc = match &magic {
            b"070701" => false,
            b"070702" => true,
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "expected newc or crc archive",
                ));
            }
        };
        let mut values = [0_u32; 13];
        for value in &mut values {
            let mut hex = [0; 8];
            input.read_exact(&mut hex)?;
            *value = std::str::from_utf8(&hex)
                .ok()
                .filter(|s| s.bytes().all(|b| b.is_ascii_hexdigit()))
                .and_then(|s| u32::from_str_radix(s, 16).ok())
                .ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, "invalid newc header field")
                })?;
        }
        let [_, mode, _, _, links, _, size, _, _, _, _, len, check] = values;
        if !(1..=65_536).contains(&len) {
            return Err(io::Error::other("invalid member name length"));
        }
        let mut name = vec![0; usize::try_from(len).map_err(io::Error::other)?];
        input.read_exact(&mut name)?;
        if name.pop() != Some(0) || name.contains(&0) {
            return Err(io::Error::other("invalid member name"));
        }
        let header = u64::from(len).saturating_add(110);
        let header_pad = header.wrapping_neg() & 3;
        skip(input, header_pad)?;
        let size_with_pad = u64::from(size).next_multiple_of(4);
        Ok(Self {
            mode,
            links,
            size,
            checksum: crc.then_some(check),
            path: PathBuf::from(OsString::from_vec(name)),
            encoded_size: header
                .saturating_add(header_pad)
                .saturating_add(size_with_pad),
        })
    }
}

pub fn copy_data(
    reader: &mut impl Read,
    out: &mut dyn Write,
    size: u32,
    checksum: Option<u32>,
) -> io::Result<()> {
    let mut limited = reader.take(u64::from(size));
    if let Some(expected) = checksum {
        let mut observed = 0_u32;
        let mut bytes = [0_u8; 8192];
        loop {
            let n = limited.read(&mut bytes)?;
            if n == 0 {
                break;
            }
            let part = bytes
                .get(..n)
                .ok_or_else(|| io::Error::other("invalid byte count"))?;
            observed = part
                .iter()
                .fold(observed, |sum, &b| sum.wrapping_add(u32::from(b)));
            out.write_all(part)?;
        }
        if observed != expected {
            return Err(io::Error::other("CPIO checksum mismatch"));
        }
    } else {
        io::copy(&mut limited, out)?;
    }
    if limited.limit() != 0 {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "truncated archive member",
        ));
    }
    Ok(())
}
