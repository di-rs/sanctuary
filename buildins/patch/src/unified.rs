use std::{ffi::OsStr, io, os::unix::ffi::OsStrExt, path::Path};

pub fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

struct Hunk<'a> {
    old: usize,
    new: usize,
    before: Vec<&'a [u8]>,
    after: Vec<&'a [u8]>,
}

pub struct Patch<'a> {
    pub before: &'a Path,
    pub after: &'a Path,
    hunks: Vec<Hunk<'a>>,
}

fn path(bytes: &[u8]) -> io::Result<&Path> {
    let bytes = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    let bytes = bytes.strip_suffix(b"\r").unwrap_or(bytes);
    let bytes = bytes.split(|b| *b == b'\t').next().unwrap_or_default();
    if bytes.is_empty() || bytes.starts_with(b"\"") || bytes.contains(&0) {
        return Err(invalid("empty, quoted or invalid patch filename"));
    }
    Ok(Path::new(OsStr::from_bytes(bytes)))
}

fn range(raw: &[u8], sign: u8) -> io::Result<(usize, usize)> {
    let bytes = raw
        .strip_prefix(&[sign])
        .ok_or_else(|| invalid("missing hunk range"))?;
    let text = std::str::from_utf8(bytes).map_err(|_| invalid("non-ASCII hunk range"))?;
    let (start, len) = text.split_once(',').unwrap_or((text, "1"));
    let number = |s: &str| {
        s.parse::<usize>()
            .map_err(|_| invalid("invalid hunk range"))
    };
    let start = number(start)?;
    let count = number(len)?;
    if start == 0 && count > 0 {
        return Err(invalid("nonempty hunk starts at line zero"));
    }
    Ok((
        if count == 0 {
            start
        } else {
            start.saturating_sub(1)
        },
        count,
    ))
}

fn trim_marker(lines: &mut [&[u8]]) {
    if let Some(last) = lines.last_mut() {
        *last = last.strip_suffix(b"\n").unwrap_or(last);
    }
}

fn parse_hunk<'a, I: Iterator<Item = &'a [u8]>>(
    header: &[u8],
    lines: &mut std::iter::Peekable<I>,
) -> io::Result<Hunk<'a>> {
    let header = header.strip_suffix(b"\n").unwrap_or(header);
    let mut words = header.split(|b| *b == b' ');
    let bad = || invalid("malformed unified hunk header");
    if words.next() != Some(b"@@") {
        return Err(bad());
    }
    let (old, old_len) = range(words.next().ok_or_else(bad)?, b'-')?;
    let (new, new_len) = range(words.next().ok_or_else(bad)?, b'+')?;
    if words.next() != Some(b"@@") {
        return Err(bad());
    }
    let mut hunk = Hunk {
        old: if old_len == 0 && old == 1 && new == 0 {
            0
        } else {
            old
        },
        new: if new_len == 0 && new == 1 && old == 0 {
            0
        } else {
            new
        },
        before: Vec::new(),
        after: Vec::new(),
    };
    while hunk.before.len() < old_len || hunk.after.len() < new_len {
        let (kind, data) = lines
            .next()
            .and_then(<[u8]>::split_first)
            .ok_or_else(|| invalid("incomplete unified hunk"))?;
        match kind {
            b' ' => {
                hunk.before.push(data);
                hunk.after.push(data);
            }
            b'-' => hunk.before.push(data),
            b'+' => hunk.after.push(data),
            _ => return Err(invalid("unexpected unified hunk line")),
        }
        if hunk.before.len() > old_len || hunk.after.len() > new_len {
            return Err(invalid("hunk exceeds declared line counts"));
        }
        if lines.peek().is_some_and(|line| line.starts_with(b"\\ ")) {
            lines.next();
            if *kind != b'+' {
                trim_marker(&mut hunk.before);
            }
            if *kind != b'-' {
                trim_marker(&mut hunk.after);
            }
        }
    }
    Ok(hunk)
}

pub fn parse(input: &[u8]) -> io::Result<Vec<Patch<'_>>> {
    let mut lines = input.split_inclusive(|b| *b == b'\n').peekable();
    let mut patches: Vec<Patch<'_>> = Vec::new();
    while let Some(line) = lines.next() {
        if let Some(old) = line.strip_prefix(b"--- ") {
            let new = lines
                .next()
                .and_then(|line| line.strip_prefix(b"+++ "))
                .ok_or_else(|| invalid("missing +++ file header"))?;
            patches.push(Patch {
                before: path(old)?,
                after: path(new)?,
                hunks: Vec::new(),
            });
        } else if line.starts_with(b"@@ ") {
            patches
                .last_mut()
                .ok_or_else(|| invalid("hunk before file header"))?
                .hunks
                .push(parse_hunk(line, &mut lines)?);
        }
    }
    if patches.is_empty() || patches.iter().any(|p| p.hunks.is_empty()) {
        return Err(invalid("no complete unified diff found"));
    }
    Ok(patches)
}

impl Patch<'_> {
    pub fn apply(&self, source: &[u8], reverse: bool) -> io::Result<Vec<u8>> {
        let lines: Vec<_> = source.split_inclusive(|b| *b == b'\n').collect();
        let mut cursor = 0usize;
        let mut offset = 0isize;
        let mut out = Vec::with_capacity(source.len());
        for hunk in &self.hunks {
            let (expected, before, after) = if reverse {
                (hunk.new, &hunk.after, &hunk.before)
            } else {
                (hunk.old, &hunk.before, &hunk.after)
            };
            let nearest = expected.saturating_add_signed(offset);
            let tail = lines
                .get(cursor..)
                .ok_or_else(|| invalid("hunk positions overlap"))?;
            let exact = nearest >= cursor
                && lines
                    .get(nearest..)
                    .is_some_and(|rest| rest.starts_with(before));
            let start = if exact {
                nearest
            } else if before.is_empty() {
                return Err(io::Error::other("insertion position is outside the input"));
            } else {
                tail.windows(before.len())
                    .enumerate()
                    .filter(|(_, part)| *part == before.as_slice())
                    .map(|(idx, _)| idx.saturating_add(cursor))
                    .min_by_key(|idx| idx.abs_diff(nearest))
                    .ok_or_else(|| io::Error::other("hunk context does not match the input"))?
            };
            let (line_no, original) = (
                isize::try_from(start).map_err(|_| invalid("line index overflow"))?,
                isize::try_from(expected).map_err(|_| invalid("line index overflow"))?,
            );
            offset = line_no.saturating_sub(original);
            for line in lines
                .get(cursor..start)
                .ok_or_else(|| invalid("hunk overlap"))?
            {
                out.extend_from_slice(line);
            }
            for line in after {
                out.extend_from_slice(line);
            }
            cursor = start.saturating_add(before.len());
        }
        for line in lines
            .get(cursor..)
            .ok_or_else(|| invalid("hunk extends past input"))?
        {
            out.extend_from_slice(line);
        }
        Ok(out)
    }
}
