#![doc = include_str!("../README.md")]

use regex::bytes::{Regex, RegexBuilder};
use std::io;

/// Compile a byte-oriented basic regular expression.
///
/// # Errors
///
/// Returns a compilation error for unsupported or malformed expressions.
pub fn basic(pattern: &str) -> io::Result<Regex> {
    let mut converted = String::new();
    let mut chars = pattern.chars();
    let mut bracket = false;
    while let Some(c) = chars.next() {
        if c == '\\' {
            let escaped = chars
                .next()
                .ok_or_else(|| io::Error::other("incomplete regex escape"))?;
            if (!bracket && "+?{}()|".contains(escaped)) || matches!(escaped, '/' | '%') {
                converted.push(escaped);
            } else {
                converted.extend(['\\', escaped]);
            }
        } else {
            if !bracket && "+?{}()|".contains(c) {
                converted.push('\\');
            }
            converted.push(c);
            if c == '[' {
                bracket = true;
            }
            if c == ']' {
                bracket = false;
            }
        }
    }
    RegexBuilder::new(&converted)
        .unicode(false)
        .build()
        .map_err(io::Error::other)
}
