use std::{
    io::{self, Write},
    str::FromStr,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Hex,
    Octal,
    Unsigned,
    Signed,
    Character,
    Name,
}

#[derive(Clone, Copy)]
pub struct Format {
    kind: Kind,
    pub size: usize,
    digits: usize,
    preview: bool,
}

impl FromStr for Format {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (text, preview) = text
            .strip_suffix('z')
            .map_or((text, false), |value| (value, true));
        let mut chars = text.chars();
        let kind = match chars.next() {
            Some('x') => Kind::Hex,
            Some('o') => Kind::Octal,
            Some('u') => Kind::Unsigned,
            Some('d') => Kind::Signed,
            Some('c') => Kind::Character,
            Some('a') => Kind::Name,
            _ => return Err("expected x, o, u, d, c or a"),
        };
        let suffix = chars.as_str();
        let size = if matches!(kind, Kind::Character | Kind::Name) {
            if !suffix.is_empty() {
                return Err("character formats take no size");
            }
            1_usize
        } else {
            match suffix {
                "1" | "C" => 1,
                "2" | "S" => 2,
                "" | "4" | "I" => 4,
                "8" | "L" => 8,
                _ => return Err("use a 1, 2, 4 or 8 byte integer"),
            }
        };
        let digits = match kind {
            Kind::Hex => size.saturating_mul(2),
            Kind::Octal => size.saturating_mul(8).div_ceil(3),
            Kind::Name | Kind::Character => 3,
            Kind::Unsigned => match size {
                1 => 3,
                2 => 5,
                4 => 10,
                _ => 20,
            },
            Kind::Signed => match size {
                1 => 4,
                2 => 6,
                4 => 11,
                _ => 20,
            },
        };
        Ok(Self {
            kind,
            size,
            digits,
            preview,
        })
    }
}

fn character(byte: u8, named: bool, out: &mut impl Write) -> io::Result<()> {
    const NAMES: [&str; 33] = [
        "nul", "soh", "stx", "etx", "eot", "enq", "ack", "bel", "bs", "ht", "nl", "vt", "ff", "cr",
        "so", "si", "dle", "dc1", "dc2", "dc3", "dc4", "nak", "syn", "etb", "can", "em", "sub",
        "esc", "fs", "gs", "rs", "us", "sp",
    ];
    let byte = if named { byte & 127 } else { byte };
    let label = if named {
        if byte == 127 {
            Some("del")
        } else {
            NAMES.get(usize::from(byte)).copied()
        }
    } else {
        match byte {
            0 => Some("\\0"),
            7 => Some("\\a"),
            8 => Some("\\b"),
            9 => Some("\\t"),
            10 => Some("\\n"),
            11 => Some("\\v"),
            12 => Some("\\f"),
            13 => Some("\\r"),
            _ => None,
        }
    };
    if let Some(label) = label {
        write!(out, " {label:>3}")
    } else if byte.is_ascii_graphic() || byte == b' ' {
        write!(out, "   {}", char::from(byte))
    } else {
        write!(out, " {byte:03o}")
    }
}

impl Format {
    pub fn row(self, row: &[u8], width: usize, big: bool, out: &mut impl Write) -> io::Result<()> {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        for chunk in row.chunks(self.size) {
            if let [byte] = chunk
                && self.size == 1
            {
                if self.kind == Kind::Hex {
                    let high = HEX.get(usize::from(byte >> 4)).copied().unwrap_or(b'0');
                    let low = HEX.get(usize::from(byte & 15)).copied().unwrap_or(b'0');
                    out.write_all(&[b' ', high, low])?;
                    continue;
                }
                if matches!(self.kind, Kind::Character | Kind::Name) {
                    character(*byte, self.kind == Kind::Name, out)?;
                    continue;
                }
            }
            let mut word = [0; 8];
            for (dst, src) in word.iter_mut().zip(chunk) {
                *dst = *src;
            }
            if big && let Some(part) = word.get_mut(..self.size) {
                part.reverse();
            }
            let value = u64::from_le_bytes(word);
            let digits = self.digits;
            match self.kind {
                Kind::Hex => write!(out, " {value:0digits$x}")?,
                Kind::Octal => write!(out, " {value:0digits$o}")?,
                Kind::Unsigned => write!(out, " {value:digits$}")?,
                Kind::Signed => {
                    let shift = u32::try_from(8_usize.saturating_sub(self.size).saturating_mul(8))
                        .unwrap_or_default();
                    let signed = value.cast_signed().wrapping_shl(shift).wrapping_shr(shift);
                    write!(out, " {signed:digits$}")?;
                }
                Kind::Character | Kind::Name => {}
            }
        }
        if self.preview {
            let missing = width
                .div_ceil(self.size)
                .saturating_sub(row.len().div_ceil(self.size));
            let padding = missing.saturating_mul(self.digits.saturating_add(1));
            write!(out, "{:padding$}  >", "")?;
            for &byte in row {
                out.write_all(&[if byte.is_ascii_graphic() || byte == b' ' {
                    byte
                } else {
                    b'.'
                }])?;
            }
            out.write_all(b"<")?;
        }
        out.write_all(b"\n")
    }
}
