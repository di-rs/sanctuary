use std::{io, path::Path};

const FLAGS: [(char, u32, bool); 22] = [
    ('s', 0x0000_0001, true),
    ('u', 0x0000_0002, true),
    ('S', 0x0000_0008, true),
    ('D', 0x0001_0000, true),
    ('i', 0x0000_0010, true),
    ('a', 0x0000_0020, true),
    ('d', 0x0000_0040, true),
    ('A', 0x0000_0080, true),
    ('c', 0x0000_0004, true),
    ('E', 0x0000_0800, false),
    ('j', 0x0000_4000, true),
    ('I', 0x0000_1000, false),
    ('t', 0x0000_8000, true),
    ('T', 0x0002_0000, true),
    ('e', 0x0008_0000, false),
    ('C', 0x0080_0000, true),
    ('x', 0x0200_0000, true),
    ('F', 0x4000_0000, true),
    ('N', 0x1000_0000, false),
    ('P', 0x2000_0000, true),
    ('V', 0x0010_0000, false),
    ('m', 0x0000_0400, true),
];

#[must_use]
pub fn display(bits: u32) -> String {
    FLAGS
        .iter()
        .map(|&(letter, bit, _)| if bits & bit == 0 { '-' } else { letter })
        .collect()
}

pub struct Change {
    op: char,
    mask: u32,
}

impl Change {
    /// Parses a single e2fs flag expression.
    ///
    /// # Errors
    /// Rejects unknown and filesystem-managed flags.
    pub fn parse(mode: &str) -> io::Result<Self> {
        let mut chars = mode.chars();
        let op = chars
            .next()
            .filter(|op| matches!(op, '+' | '-' | '='))
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "expected +, - or ="))?;
        let mut mask = 0;
        for ch in chars {
            let (_, bit, _) = FLAGS
                .iter()
                .find(|&&(letter, _, writable)| ch == letter && writable)
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("unknown or read-only flag {ch}"),
                    )
                })?;
            mask |= bit;
        }
        Ok(Self { op, mask })
    }

    #[must_use]
    pub fn apply(&self, old: u32) -> u32 {
        match self.op {
            '+' => old | self.mask,
            '-' => old & !self.mask,
            _ => {
                (old & !FLAGS
                    .iter()
                    .filter(|row| row.2)
                    .fold(0, |acc, row| acc | row.1))
                    | self.mask
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn open(path: &Path) -> io::Result<std::os::fd::OwnedFd> {
    use rustix::fs::{Mode, OFlags, open};
    let fd = open(
        path,
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK,
        Mode::empty(),
    )?;
    let ty = rustix::fs::FileType::from_raw_mode(rustix::fs::fstat(&fd)?.st_mode);
    if !matches!(
        ty,
        rustix::fs::FileType::RegularFile | rustix::fs::FileType::Directory
    ) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a regular file or directory",
        ));
    }
    Ok(fd)
}

/// Reads the inode flags.
///
/// # Errors
/// Returns operating system errors or an unsupported error outside Linux.
#[cfg(target_os = "linux")]
pub fn read(path: &Path) -> io::Result<u32> {
    Ok(rustix::fs::ioctl_getflags(open(path)?)?.bits())
}

/// Changes inode flags through one open descriptor.
///
/// # Errors
/// Returns operating system errors or an unsupported error outside Linux.
#[cfg(target_os = "linux")]
pub fn change(path: &Path, update: &Change) -> io::Result<()> {
    use rustix::fs::{IFlags, ioctl_getflags, ioctl_setflags};
    let file = open(path)?;
    let old = ioctl_getflags(&file)?.bits();
    ioctl_setflags(file, IFlags::from_bits_retain(update.apply(old)))?;
    Ok(())
}

/// Reads Linux inode flags.
///
/// # Errors
/// This platform lacks the Linux inode flag ioctl.
#[cfg(not(target_os = "linux"))]
pub fn read(_: &Path) -> io::Result<u32> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Changes Linux inode flags.
///
/// # Errors
/// This platform lacks the Linux inode flag ioctl.
#[cfg(not(target_os = "linux"))]
pub fn change(_: &Path, _: &Change) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}
