#[derive(Clone, Copy)]
pub enum Charset {
    Ascii,
    Latin1,
    Utf8,
    Utf16(bool),
    Utf32(bool),
}

pub const NAMES: [&str; 7] = [
    "ASCII",
    "ISO-8859-1",
    "UTF-8",
    "UTF-16BE",
    "UTF-16LE",
    "UTF-32BE",
    "UTF-32LE",
];

pub enum Step {
    Scalar(char, usize),
    Invalid(usize),
    Incomplete,
}

impl Charset {
    pub fn parse(raw: &str) -> Option<Self> {
        let name: String = raw
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_uppercase())
            .collect();
        match name.as_str() {
            "ASCII" | "USASCII" | "ANSIX341968" | "ISO646US" => Some(Self::Ascii),
            "ISO88591" | "LATIN1" | "L1" | "CP819" | "IBM819" => Some(Self::Latin1),
            "UTF8" => Some(Self::Utf8),
            "UTF16BE" => Some(Self::Utf16(false)),
            "UTF16LE" => Some(Self::Utf16(true)),
            "UTF32BE" => Some(Self::Utf32(false)),
            "UTF32LE" => Some(Self::Utf32(true)),
            _ => None,
        }
    }

    pub fn decode(self, bytes: &[u8]) -> Step {
        let Some(&head) = bytes.first() else {
            return Step::Incomplete;
        };
        match self {
            Self::Ascii if !head.is_ascii() => Step::Invalid(1),
            Self::Ascii | Self::Latin1 => Step::Scalar(char::from(head), 1),
            Self::Utf8 => {
                let width = match head {
                    0..=0x7f => return Step::Scalar(char::from(head), 1),
                    0xc2..=0xdf => 2,
                    0xe0..=0xef => 3,
                    0xf0..=0xf4 => 4,
                    _ => return Step::Invalid(1),
                };
                let raw = bytes.get(..width).unwrap_or(bytes);
                match str::from_utf8(raw) {
                    Ok(text) => text
                        .chars()
                        .next()
                        .map_or(Step::Incomplete, |c| Step::Scalar(c, width)),
                    Err(e) => e.error_len().map_or(Step::Incomplete, Step::Invalid),
                }
            }
            Self::Utf16(little) => {
                let Some((pair, rest)) = bytes.split_first_chunk::<2>() else {
                    return Step::Incomplete;
                };
                let word = |b: &[u8; 2]| {
                    if little {
                        u16::from_le_bytes(*b)
                    } else {
                        u16::from_be_bytes(*b)
                    }
                };
                let first = word(pair);
                if !(0xd800..=0xdbff).contains(&first) {
                    return char::from_u32(u32::from(first))
                        .map_or(Step::Invalid(2), |c| Step::Scalar(c, 2));
                }
                let Some(second) = rest.first_chunk::<2>() else {
                    return Step::Incomplete;
                };
                let mut decoded = char::decode_utf16([first, word(second)]);
                decoded
                    .next()
                    .and_then(Result::ok)
                    .map_or(Step::Invalid(2), |c| Step::Scalar(c, 4))
            }
            Self::Utf32(little) => {
                let Some(word) = bytes.first_chunk::<4>() else {
                    return Step::Incomplete;
                };
                let code = if little {
                    u32::from_le_bytes(*word)
                } else {
                    u32::from_be_bytes(*word)
                };
                char::from_u32(code).map_or(Step::Invalid(4), |c| Step::Scalar(c, 4))
            }
        }
    }

    pub fn encode(self, scalar: char, output: &mut Vec<u8>) -> bool {
        match self {
            Self::Ascii if !scalar.is_ascii() => return false,
            Self::Ascii | Self::Latin1 => {
                let Ok(byte) = u8::try_from(scalar) else {
                    return false;
                };
                output.push(byte);
            }
            Self::Utf8 => output.extend_from_slice(scalar.encode_utf8(&mut [0; 4]).as_bytes()),
            Self::Utf16(little) => {
                for &word in scalar.encode_utf16(&mut [0; 2]).iter() {
                    output.extend(if little {
                        word.to_le_bytes()
                    } else {
                        word.to_be_bytes()
                    });
                }
            }
            Self::Utf32(little) => {
                let value = u32::from(scalar);
                output.extend(if little {
                    value.to_le_bytes()
                } else {
                    value.to_be_bytes()
                });
            }
        }
        true
    }
    pub const fn ascii_compatible(self) -> bool {
        matches!(self, Self::Ascii | Self::Latin1 | Self::Utf8)
    }
}
