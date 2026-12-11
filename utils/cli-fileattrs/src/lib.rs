pub mod flags;

use data_encoding::{BASE64, HEXLOWER, HEXLOWER_PERMISSIVE};
use std::io::{self, Write};

#[derive(Clone, Copy)]
pub enum Encoding {
    Auto,
    Text,
    Hex,
    Base64,
}

/// Writes a value in the attr dump format.
///
/// # Errors
/// Returns an error if writing the destination fails.
pub fn write_value(mut out: impl Write, data: &[u8], encoding: Encoding) -> io::Result<()> {
    match encoding {
        Encoding::Hex => write!(out, "0x{}", HEXLOWER.encode(data)),
        Encoding::Base64 => write!(out, "0s{}", BASE64.encode(data)),
        Encoding::Auto
            if data
                .iter()
                .filter(|&&b| !b.is_ascii_graphic() && b != b' ')
                .count()
                .saturating_mul(8)
                > data.len() =>
        {
            write!(out, "0s{}", BASE64.encode(data))
        }
        Encoding::Auto | Encoding::Text => {
            out.write_all(b"\"")?;
            for &byte in data.strip_suffix(b"\0").unwrap_or(data) {
                match byte {
                    b'"' | b'\\' => out.write_all(&[b'\\', byte])?,
                    0 | b'\n' | b'\r' => write!(out, "\\{byte:03o}")?,
                    _ => out.write_all(&[byte])?,
                }
            }
            out.write_all(b"\"")
        }
    }
}

/// Reads attr text, hex, or base64 syntax.
///
/// # Errors
/// Rejects invalid encoded values.
pub fn decode_value(value: &[u8]) -> io::Result<Vec<u8>> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidInput, "invalid attribute value");
    if let [b'0', format @ (b'x' | b'X' | b's' | b'S'), data @ ..] = value {
        let data = data
            .iter()
            .copied()
            .filter(|b| !b.is_ascii_whitespace())
            .collect::<Vec<_>>();
        let decoder = if format.eq_ignore_ascii_case(&b'x') {
            HEXLOWER_PERMISSIVE
        } else {
            BASE64
        };
        return decoder.decode(&data).map_err(|_| invalid());
    }
    let mut text = value
        .strip_prefix(b"\"")
        .and_then(|body| body.strip_suffix(b"\""))
        .unwrap_or(value);
    let mut decoded = Vec::with_capacity(text.len());
    while let Some((&byte, tail)) = text.split_first() {
        text = tail;
        if byte != b'\\' {
            decoded.push(byte);
        } else if let Some((&escape @ (b'\\' | b'"'), rest)) = text.split_first() {
            decoded.push(escape);
            text = rest;
        } else if text.first().is_some_and(|b| matches!(b, b'0'..=b'7')) {
            let digits = text
                .iter()
                .take(3)
                .take_while(|b| matches!(b, b'0'..=b'7'))
                .count();
            let (octal, rest) = text.split_at_checked(digits).ok_or_else(invalid)?;
            let byte = octal
                .iter()
                .fold(0u8, |acc, &digit| acc.wrapping_shl(3) | (digit & 7));
            decoded.push(byte);
            text = rest;
        } else {
            decoded.push(byte);
        }
    }
    Ok(decoded)
}

pub mod acl;
