//! Linux POSIX ACL xattr records.
use std::io;

/// A single Linux POSIX ACL xattr record.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Entry {
    /// Linux entry kind.
    pub tag: u16,
    /// Read, write and execute bits.
    pub perm: u16,
    /// Numeric qualifier for named users or groups.
    pub id: u32,
}

/// Decode a version-2 Linux POSIX ACL xattr.
///
/// # Errors
/// Rejects invalid versions, truncated records, unknown tags and out-of-range permissions.
pub fn decode(raw: &[u8]) -> io::Result<Vec<Entry>> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid Linux POSIX ACL");
    let data = raw.strip_prefix(&2_u32.to_le_bytes()).ok_or_else(invalid)?;
    let (blocks, remainder) = data.as_chunks::<8>();
    if !remainder.is_empty() {
        return Err(invalid());
    }
    let mut result = Vec::with_capacity(blocks.len());
    for &[tag_low, tag_high, perm_low, perm_high, id0, id1, id2, id3] in blocks {
        let tag = u16::from_le_bytes([tag_low, tag_high]);
        let perm = u16::from_le_bytes([perm_low, perm_high]);
        if !matches!(tag, 1 | 2 | 4 | 8 | 16 | 32) || perm > 7 {
            return Err(invalid());
        }
        result.push(Entry {
            tag,
            perm,
            id: u32::from_le_bytes([id0, id1, id2, id3]),
        });
    }
    Ok(result)
}
