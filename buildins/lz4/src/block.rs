use std::io;

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid LZ4 block")
}

fn length(out: &mut Vec<u8>, count: usize) {
    if let Some(extra) = count.checked_sub(15) {
        out.extend(std::iter::repeat_n(255, extra / 255));
        out.push(u8::try_from(extra % 255).unwrap_or_default());
    }
}

fn token(out: &mut Vec<u8>, literals: &[u8], matched: usize) {
    let first = u8::try_from(literals.len().min(15)).unwrap_or_default();
    let last = u8::try_from(matched.min(15)).unwrap_or_default();
    out.push((first << 4) | last);
    length(out, literals.len());
    out.extend_from_slice(literals);
}

fn hash(data: &[u8]) -> Option<usize> {
    let key = u32::from_le_bytes(data.first_chunk::<4>().copied()?);
    usize::try_from(key.wrapping_mul(2_654_435_761) >> 19).ok()
}

fn common_prefix(older: &[u8], current: &[u8]) -> usize {
    let (prefix, tail) = current.as_chunks::<8>();
    let mut n = 0usize;
    for (a, b) in older.as_chunks::<8>().0.iter().zip(prefix) {
        let diff = u64::from_le_bytes(*a) ^ u64::from_le_bytes(*b);
        if diff != 0 {
            return n
                .saturating_add(usize::try_from(diff.trailing_zeros() / 8).unwrap_or_default());
        }
        n = n.saturating_add(8);
    }
    n.saturating_add(
        older
            .get(n..)
            .unwrap_or_default()
            .iter()
            .zip(tail)
            .take_while(|(a, b)| a == b)
            .count(),
    )
}

pub fn encode(block: &[u8], table: &mut [u16], out: &mut Vec<u8>) -> io::Result<()> {
    table.fill(0);
    out.clear();
    let mut pos = 0usize;
    let mut anchor = 0usize;
    let mut probes = 32usize;
    while block.len().saturating_sub(pos) >= 12 {
        let remainder = block.get(pos..).ok_or_else(invalid)?;
        let slot = table
            .get_mut(hash(remainder).ok_or_else(invalid)?)
            .ok_or_else(invalid)?;
        let current = u16::try_from(pos).map_err(io::Error::other)?;
        let older = usize::from(std::mem::replace(slot, current));
        let reference = block.get(older..).ok_or_else(invalid)?;
        if older == pos || reference.first_chunk::<4>() != remainder.first_chunk::<4>() {
            pos = pos.saturating_add(probes >> 5);
            probes = probes.saturating_add(1);
            continue;
        }
        let distance = current.saturating_sub(u16::try_from(older).map_err(io::Error::other)?);
        let available = remainder.len().saturating_sub(5);
        let matched = common_prefix(reference, remainder.get(..available).ok_or_else(invalid)?);
        probes = 32;
        token(
            out,
            block.get(anchor..pos).ok_or_else(invalid)?,
            matched.saturating_sub(4),
        );
        out.extend_from_slice(&distance.to_le_bytes());
        length(out, matched.saturating_sub(4));
        pos = pos.saturating_add(matched);
        anchor = pos;
    }
    token(out, block.get(anchor..).ok_or_else(invalid)?, 0);
    Ok(())
}

fn next_length(mut len: usize, src: &mut &[u8], limit: usize) -> io::Result<usize> {
    if len == 15 {
        loop {
            let byte = src.split_off_first().ok_or_else(invalid)?;
            len = len
                .checked_add(usize::from(*byte))
                .filter(|n| *n <= limit)
                .ok_or_else(invalid)?;
            if *byte != 255 {
                break;
            }
        }
    }
    Ok(len)
}

pub fn decode(mut src: &[u8], out: &mut Vec<u8>, limit: usize) -> io::Result<()> {
    while let Some(token) = src.split_off_first().copied() {
        let len = next_length(usize::from(token >> 4), &mut src, limit)?;
        let end = out
            .len()
            .checked_add(len)
            .filter(|n| *n <= limit)
            .ok_or_else(invalid)?;
        let bytes = src.split_off(..len).ok_or_else(invalid)?;
        out.extend_from_slice(bytes);
        if src.is_empty() {
            return Ok(());
        }
        let offset = usize::from(u16::from_le_bytes(
            src.split_off(..2)
                .ok_or_else(invalid)?
                .try_into()
                .map_err(io::Error::other)?,
        ));
        let mut origin = end
            .checked_sub(offset)
            .filter(|_| offset > 0)
            .ok_or_else(invalid)?;
        let len = next_length(usize::from(token & 15), &mut src, limit)?
            .checked_add(4)
            .ok_or_else(invalid)?;
        let target = end
            .checked_add(len)
            .filter(|n| *n <= limit)
            .ok_or_else(invalid)?;
        while out.len() < target {
            let available = target
                .saturating_sub(out.len())
                .min(out.len().saturating_sub(origin));
            out.extend_from_within(origin..origin.saturating_add(available));
            if out.len() == target {
                break;
            }
            origin = end.saturating_sub(offset);
        }
    }
    Err(invalid())
}
