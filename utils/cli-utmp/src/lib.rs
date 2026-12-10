#![doc = include_str!("../README.md")]

use std::{
    fs::File,
    io::{self, BufRead, BufReader, Read},
    path::Path,
};

pub struct Record<'a> {
    pub kind: i16,
    pub pid: i32,
    pub id: &'a [u8],
    pub user: &'a [u8],
    pub terminal: &'a [u8],
    pub host: &'a [u8],
    pub timestamp: i64,
    pub microseconds: i64,
    pub address: [u8; 16],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Format {
    Linux32,
    Linux64,
    Darwin,
}

impl std::str::FromStr for Format {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "linux32" => Ok(Self::Linux32),
            "linux64" => Ok(Self::Linux64),
            "darwin" => Ok(Self::Darwin),
            _ => Err("expected linux32, linux64, or darwin"),
        }
    }
}

impl Format {
    #[must_use]
    pub const fn native_linux() -> Self {
        if cfg!(any(
            target_arch = "aarch64",
            target_arch = "s390x",
            target_arch = "loongarch64"
        )) {
            Self::Linux64
        } else {
            Self::Linux32
        }
    }

    #[must_use]
    pub const fn size(self) -> usize {
        match self {
            Self::Linux32 => 384,
            Self::Linux64 => 400,
            Self::Darwin => 628,
        }
    }

    fn choose(prefix: &[u8], length: u64) -> Self {
        if prefix.starts_with(b"utmpx-1.00\0") {
            return Self::Darwin;
        }
        match (length.is_multiple_of(384), length.is_multiple_of(400)) {
            (true, false) => Self::Linux32,
            (false, true) => Self::Linux64,
            _ => Self::native_linux(),
        }
    }

    fn decode(self, bytes: &[u8]) -> io::Result<Record<'_>> {
        let (kind, pid, id, user, user_width, terminal, host, time) = match self {
            Self::Darwin => (296, 292, 256, 0, 256, 260, 308, 300),
            Self::Linux32 => (0, 4, 40, 44, 32, 8, 76, 340),
            Self::Linux64 => (0, 4, 40, 44, 32, 8, 76, 344),
        };
        let (timestamp, microseconds, address) = match self {
            Self::Linux64 => (
                i64::from_ne_bytes(number(bytes, time)?),
                i64::from_ne_bytes(number(bytes, 352)?),
                number(bytes, 360)?,
            ),
            Self::Linux32 => (
                i64::from(i32::from_ne_bytes(number(bytes, time)?)),
                i64::from(i32::from_ne_bytes(number(bytes, 344)?)),
                number(bytes, 348)?,
            ),
            Self::Darwin => (
                i64::from(i32::from_ne_bytes(number(bytes, time)?)),
                i64::from(i32::from_ne_bytes(number(bytes, 304)?)),
                [0; 16],
            ),
        };
        Ok(Record {
            kind: i16::from_ne_bytes(number(bytes, kind)?),
            pid: i32::from_ne_bytes(number(bytes, pid)?),
            id: text(bytes, id, 4),
            user: text(bytes, user, user_width),
            terminal: text(bytes, terminal, 32),
            host: text(bytes, host, 256),
            timestamp,
            microseconds,
            address,
        })
    }
}

fn text(bytes: &[u8], offset: usize, width: usize) -> &[u8] {
    bytes
        .get(offset..offset.saturating_add(width))
        .unwrap_or_default()
        .split(|&byte| byte == 0)
        .next()
        .unwrap_or_default()
}

fn number<const N: usize>(bytes: &[u8], offset: usize) -> io::Result<[u8; N]> {
    bytes
        .get(offset..)
        .and_then(|rest| rest.first_chunk())
        .copied()
        .ok_or_else(|| io::Error::other("truncated login record"))
}

/// Decode complete records, including non-login events, in file order.
///
/// # Errors
/// Returns input and callback errors.
pub fn read_records(
    reader: impl BufRead,
    length: u64,
    consume: impl FnMut(Record<'_>) -> io::Result<()>,
) -> io::Result<()> {
    read_format(reader, length, None, consume)
}

fn read_format(
    mut reader: impl BufRead,
    length: u64,
    format: Option<Format>,
    mut consume: impl FnMut(Record<'_>) -> io::Result<()>,
) -> io::Result<()> {
    let mut prefix = [0; 11];
    match reader.read_exact(&mut prefix) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
        Err(error) => return Err(error),
    }
    let format = format.unwrap_or_else(|| Format::choose(&prefix, length));
    let mut reader = prefix.as_slice().chain(reader);
    let mut record = vec![0; format.size()];
    loop {
        match reader.read_exact(&mut record) {
            Ok(()) => consume(format.decode(&record)?)?,
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(error) => return Err(error),
        }
    }
}

/// Read the selected database, or the system login file when no path is given.
///
/// # Errors
/// Returns open, input and callback errors.
pub fn records(
    path: Option<&Path>,
    consume: impl FnMut(Record<'_>) -> io::Result<()>,
) -> io::Result<()> {
    records_with_format(path, None, consume)
}

/// Read records with an optional explicit source layout.
///
/// # Errors
/// Returns open, input and callback errors.
pub fn records_with_format(
    path: Option<&Path>,
    format: Option<Format>,
    consume: impl FnMut(Record<'_>) -> io::Result<()>,
) -> io::Result<()> {
    let default = if cfg!(target_os = "macos") {
        "/var/run/utmpx"
    } else {
        "/var/run/utmp"
    };
    let file = match File::open(path.unwrap_or_else(|| Path::new(default))) {
        Err(error) if path.is_none() && error.kind() == io::ErrorKind::NotFound => return Ok(()),
        result => result?,
    };
    let length = file.metadata()?.len();
    read_format(BufReader::new(file), length, format, consume)
}

/// Visit active user records in database order.
///
/// # Errors
/// Returns input and callback errors.
pub fn visit(
    path: Option<&Path>,
    consume: impl FnMut(Record<'_>) -> io::Result<()>,
) -> io::Result<()> {
    visit_with_format(path, None, consume)
}

/// Visit active users using the supplied source layout or the normal detection rules.
///
/// # Errors
/// Returns input and callback errors.
pub fn visit_with_format(
    path: Option<&Path>,
    format: Option<Format>,
    mut consume: impl FnMut(Record<'_>) -> io::Result<()>,
) -> io::Result<()> {
    records_with_format(path, format, |record| {
        if record.kind == 7 && !record.user.is_empty() {
            consume(record)?;
        }
        Ok(())
    })
}
