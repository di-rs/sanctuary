use nix::unistd::{AccessFlags, access};
use std::{
    ffi::OsStr,
    io::{self, BufRead, Read},
    os::unix::ffi::OsStrExt,
    path::Path,
};
type Emit<'a> = dyn FnMut(&[u8]) -> io::Result<bool> + 'a;
fn bad() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid locate database")
}
fn byte(r: &mut impl BufRead) -> io::Result<Option<u8>> {
    let first = r.fill_buf()?.first().copied();
    if first.is_some() {
        r.consume(1);
    }
    Ok(first)
}
fn filled<const N: usize>(r: &mut impl Read) -> io::Result<[u8; N]> {
    let mut buffer = [0; N];
    r.read_exact(&mut buffer)?;
    Ok(buffer)
}
fn string(r: &mut impl BufRead, dest: &mut Vec<u8>) -> io::Result<()> {
    let prior = dest.len();
    let remaining = (1024_usize * 1024).checked_sub(prior).ok_or_else(bad)?;
    r.take(u64::try_from(remaining).map_err(io::Error::other)?)
        .read_until(0, dest)?;
    if dest.len() == prior || dest.pop() != Some(0) {
        return Err(bad());
    }
    Ok(())
}
fn prefix(delta: i32, previous: usize, path: &mut Vec<u8>) -> io::Result<usize> {
    let used = i64::try_from(previous)
        .map_err(io::Error::other)?
        .checked_add(i64::from(delta))
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(bad)?;
    if used > path.len() {
        return Err(bad());
    }
    path.truncate(used);
    Ok(used)
}
fn locate02(r: &mut impl BufRead, emit: &mut Emit<'_>) -> io::Result<()> {
    let mut used = 0;
    let mut path = Vec::new();
    while let Some(code) = byte(r)? {
        let delta = if code == 128 {
            i32::from(i16::from_be_bytes(filled(r)?))
        } else {
            i32::from(i8::from_ne_bytes([code]))
        };
        used = prefix(delta, used, &mut path)?;
        string(r, &mut path)?;
        if !emit(&path)? {
            break;
        }
    }
    Ok(())
}
fn bsd(r: &mut impl BufRead, emit: &mut Emit<'_>) -> io::Result<()> {
    let pairs = filled::<256>(r)?;
    let mut used = 0;
    let mut path = Vec::new();
    let mut next = byte(r)?;
    while let Some(code) = next {
        let magnitude = match code {
            0..=28 => i32::from(code),
            30 => i32::from_be_bytes(filled(r)?),
            _ => return Err(bad()),
        };
        used = prefix(magnitude.checked_sub(14).ok_or_else(bad)?, used, &mut path)?;
        loop {
            next = byte(r)?;
            match next {
                None | Some(0..=30) => break,
                Some(31) => path.push(byte(r)?.ok_or_else(bad)?),
                Some(c @ 32..=127) => path.push(c),
                Some(c) => {
                    let pair = pairs
                        .as_chunks::<2>()
                        .0
                        .get(usize::from(c & 127))
                        .ok_or_else(bad)?;
                    path.extend_from_slice(pair);
                }
            }
            if path.len() > 1024 * 1024 {
                return Err(bad());
            }
        }
        if !emit(&path)? {
            break;
        }
    }
    Ok(())
}
fn mlocate(r: &mut impl BufRead, emit: &mut Emit<'_>) -> io::Result<()> {
    let config = u64::from(u32::from_be_bytes(filled(r)?));
    let [version, visibility, _, _] = filled(r)?;
    if version != 0 || visibility > 1 {
        return Err(bad());
    }
    let mut dir = Vec::new();
    string(r, &mut dir)?;
    if io::copy(&mut r.take(config), &mut io::sink())? != config {
        return Err(bad());
    }
    let root = Path::new(OsStr::from_bytes(&dir));
    let visible_root = visibility == 0
        || root
            .parent()
            .is_none_or(|p| access(p, AccessFlags::R_OK | AccessFlags::X_OK).is_ok());
    if visible_root && !emit(&dir)? {
        return Ok(());
    }
    let mut path = Vec::new();
    while !r.fill_buf()?.is_empty() {
        filled::<16>(r)?;
        dir.clear();
        string(r, &mut dir)?;
        let visible = visibility == 0
            || access(
                Path::new(OsStr::from_bytes(&dir)),
                AccessFlags::R_OK | AccessFlags::X_OK,
            )
            .is_ok();
        loop {
            match byte(r)? {
                Some(2) => break,
                Some(0 | 1) => {
                    path.clear();
                    path.extend_from_slice(&dir);
                    if !dir.ends_with(b"/") {
                        path.push(b'/');
                    }
                    let start = path.len();
                    string(r, &mut path)?;
                    let child = path.get(start..).ok_or_else(bad)?;
                    if child.is_empty() || child.contains(&b'/') || matches!(child, b"." | b"..") {
                        return Err(bad());
                    }
                    if visible && !emit(&path)? {
                        return Ok(());
                    }
                }
                _ => return Err(bad()),
            }
        }
    }
    Ok(())
}
pub fn visit(mut r: impl BufRead, emit: &mut Emit<'_>) -> io::Result<()> {
    let start = r.fill_buf()?;
    if start.starts_with(b"\0LOCATE02\0") {
        r.consume(10);
        locate02(&mut r, emit)
    } else if start.starts_with(b"\0mlocate") {
        r.consume(8);
        mlocate(&mut r, emit)
    } else if start.starts_with(b"\0plocate") {
        Err(io::Error::other("plocate databases are unsupported"))
    } else {
        bsd(&mut r, emit)
    }
}
