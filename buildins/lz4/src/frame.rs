use crate::block;
use std::hash::Hasher;
use std::io::{self, Read, Write};
use twox_hash::XxHash32;

const MAGIC: u32 = 0x184d_2204;
const SIZE: usize = 64 * 1024;

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid or unsupported LZ4 frame",
    )
}

fn number(input: &mut impl Read) -> io::Result<u32> {
    let mut word = [0; 4];
    input.read_exact(&mut word)?;
    Ok(u32::from_le_bytes(word))
}

fn digest(bytes: &[u8]) -> u8 {
    u8::try_from((XxHash32::oneshot(0, bytes) >> 8) & 255).unwrap_or_default()
}

pub fn encode(mut input: impl Read, mut out: impl Write) -> io::Result<()> {
    let mut hash = XxHash32::with_seed(0);
    let mut table = vec![0u16; 8192];
    let mut packed = Vec::with_capacity(SIZE);
    let mut block = Vec::with_capacity(SIZE);
    let header = [0x64, 0x40];
    out.write_all(&MAGIC.to_le_bytes())?;
    out.write_all(&header)?;
    out.write_all(&[digest(&header)])?;
    loop {
        block.clear();
        input.by_ref().take(65_536).read_to_end(&mut block)?;
        if block.is_empty() {
            break;
        }
        hash.write(&block);
        block::encode(&block, &mut table, &mut packed)?;
        let (bytes, flag) = if packed.len() < block.len() {
            (&packed, 0)
        } else {
            (&block, 0x8000_0000)
        };
        let len = u32::try_from(bytes.len()).map_err(io::Error::other)?;
        out.write_all(&(len | flag).to_le_bytes())?;
        out.write_all(bytes)?;
    }
    out.write_all(&0u32.to_le_bytes())?;
    out.write_all(&hash.finish_32().to_le_bytes())
}

fn data(input: &mut impl Read, out: &mut impl Write) -> io::Result<()> {
    let mut header = [0; 2];
    input.read_exact(&mut header)?;
    let [flags, bd] = header;
    if flags >> 6 != 1 || flags & 3 != 0 || bd & 0x8f != 0 {
        return Err(invalid());
    }
    let max = match bd >> 4 {
        4 => SIZE,
        5 => SIZE * 4,
        6 => SIZE * 16,
        7 => SIZE * 64,
        _ => return Err(invalid()),
    };
    let mut parts = Vec::from(header);
    let expected_size = if flags & 8 != 0 {
        let mut size = [0; 8];
        input.read_exact(&mut size)?;
        parts.extend_from_slice(&size);
        Some(u64::from_le_bytes(size))
    } else {
        None
    };
    let mut check = [0];
    input.read_exact(&mut check)?;
    if check != [digest(&parts)] {
        return Err(invalid());
    }
    let mut hash = XxHash32::with_seed(0);
    let mut size = 0u64;
    let mut packed = Vec::new();
    let mut decoded = Vec::new();
    loop {
        let field = number(input)?;
        if field == 0 {
            break;
        }
        let len = usize::try_from(field & 0x7fff_ffff).map_err(io::Error::other)?;
        if len > max {
            return Err(invalid());
        }
        packed.resize(len, 0);
        input.read_exact(&mut packed)?;
        if flags & 0x10 != 0 && number(input)? != XxHash32::oneshot(0, &packed) {
            return Err(invalid());
        }
        let start = decoded.len();
        if field & 0x8000_0000 != 0 {
            decoded.extend_from_slice(&packed);
        } else {
            block::decode(&packed, &mut decoded, start.saturating_add(max))?;
        }
        let bytes = decoded.get(start..).ok_or_else(invalid)?;
        size = size
            .checked_add(u64::try_from(bytes.len()).map_err(io::Error::other)?)
            .ok_or_else(invalid)?;
        if flags & 4 != 0 {
            hash.write(bytes);
        }
        out.write_all(bytes)?;
        if flags & 0x20 != 0 {
            decoded.clear();
        } else if decoded.len() > SIZE {
            let excess = decoded.len().saturating_sub(SIZE);
            decoded.copy_within(excess.., 0);
            decoded.truncate(SIZE);
        }
    }
    if expected_size.is_some_and(|expected| expected != size)
        || (flags & 4 != 0 && hash.finish_32() != number(input)?)
    {
        return Err(invalid());
    }
    Ok(())
}

pub fn decode(mut input: impl Read, mut out: impl Write) -> io::Result<()> {
    let mut seen = false;
    loop {
        let mut bytes = [0; 4];
        let (first, rest) = bytes.split_at_mut(1);
        match input.read_exact(first) {
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof && seen => return Ok(()),
            result => result?,
        }
        input.read_exact(rest)?;
        match u32::from_le_bytes(bytes) {
            MAGIC => data(&mut input, &mut out)?,
            0x184d_2a50..=0x184d_2a5f => {
                let size = u64::from(number(&mut input)?);
                if io::copy(&mut input.by_ref().take(size), &mut io::sink())? != size {
                    return Err(invalid());
                }
            }
            _ => return Err(invalid()),
        }
        seen = true;
    }
}
