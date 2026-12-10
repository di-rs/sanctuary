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
    let mut branch_start = true;
    let mut can_repeat = false;
    while let Some(c) = chars.next() {
        if c == '\\' {
            let escaped = chars
                .next()
                .ok_or_else(|| io::Error::other("incomplete regex escape"))?;
            branch_start = !bracket && matches!(escaped, '(' | '|');
            let operator =
                !bracket && ("}()|".contains(escaped) || (can_repeat && "+?{".contains(escaped)));
            if operator || matches!(escaped, '/' | '%') {
                converted.push(escaped);
            } else {
                converted.extend(['\\', escaped]);
            }
            can_repeat = !branch_start;
        } else {
            let rest = chars.as_str();
            let branch_end = rest.is_empty() || rest.starts_with(r"\)") || rest.starts_with(r"\|");
            let start_anchor = !bracket && c == '^' && branch_start;
            if !bracket
                && ("+?{}()|".contains(c)
                    || (c == '*' && !can_repeat)
                    || (c == '^' && !branch_start)
                    || (c == '$' && !branch_end))
            {
                converted.push('\\');
            }
            converted.push(c);
            can_repeat = !start_anchor;
            branch_start = false;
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
