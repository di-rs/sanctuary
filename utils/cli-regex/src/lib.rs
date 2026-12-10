#![doc = include_str!("../README.md")]

mod captures;
pub use captures::CapturingRegex;

use regex::bytes::{Regex, RegexBuilder};
use std::io;

struct BracketMember<'a> {
    text: &'a str,
    range_endpoint: bool,
}

fn escaped_class_byte(source: &str) -> Option<(u8, usize)> {
    let escaped = source.strip_prefix('\\')?;
    if let Some(hex) = escaped.strip_prefix('x') {
        return u8::from_str_radix(hex.get(..2)?, 16).ok().map(|b| (b, 4));
    }
    let byte = match escaped.bytes().next()? {
        b'a' => 7,
        b'f' => 12,
        b'n' => b'\n',
        b'r' => b'\r',
        b't' => b'\t',
        b'v' => 11,
        _ => return None,
    };
    Some((byte, 2))
}

fn range_value(text: &str) -> Option<u32> {
    escaped_class_byte(text)
        .map(|(byte, _)| u32::from(byte))
        .or_else(|| text.chars().next().map(u32::from))
}

fn bracket_member<'a>(
    chars: &mut std::str::Chars<'a>,
    extended: bool,
) -> io::Result<BracketMember<'a>> {
    let source = chars.as_str();
    let first = chars
        .next()
        .ok_or_else(|| io::Error::other("unclosed bracket expression"))?;
    if extended && let Some((_, width)) = escaped_class_byte(source) {
        let (text, rest) = source.split_at(width);
        *chars = rest.chars();
        return Ok(BracketMember {
            text,
            range_endpoint: true,
        });
    }
    let delimiter = match (first, chars.clone().next()) {
        ('[', Some(':')) => ":]",
        ('[', Some('.')) => ".]",
        ('[', Some('=')) => "=]",
        _ => {
            return Ok(BracketMember {
                text: source.split_at(first.len_utf8()).0,
                range_endpoint: true,
            });
        }
    };
    chars.next();
    let (name, rest) = chars
        .as_str()
        .split_once(delimiter)
        .ok_or_else(|| io::Error::other("unclosed bracket member"))?;
    *chars = rest.chars();
    if delimiter == ":]" {
        return Ok(BracketMember {
            text: source.split_at(source.len().saturating_sub(rest.len())).0,
            range_endpoint: false,
        });
    }
    if name.len() != 1 {
        return Err(io::Error::other("invalid byte collation element"));
    }
    Ok(BracketMember {
        text: name,
        range_endpoint: delimiter == ".]",
    })
}

fn class_text(converted: &mut String, member: &str) {
    if matches!(member, "\\" | "[" | "]" | "-" | "^" | "&" | "~") {
        converted.push('\\');
    }
    converted.push_str(member);
}

fn bracket_expression(
    chars: &mut std::str::Chars<'_>,
    converted: &mut String,
    extended: bool,
) -> io::Result<()> {
    let negated = chars.as_str().starts_with('^');
    if negated {
        chars.next();
    }
    let mut members = String::new();
    loop {
        let first = bracket_member(chars, extended)?;
        if let Some(after_dash) = chars.as_str().strip_prefix('-')
            && !after_dash.starts_with(']')
            && !after_dash.is_empty()
        {
            chars.next();
            let last = bracket_member(chars, extended)?;
            if !first.range_endpoint || !last.range_endpoint {
                return Err(io::Error::other("invalid bracket range endpoint"));
            }
            if range_value(first.text) <= range_value(last.text) {
                class_text(&mut members, first.text);
                members.push('-');
                class_text(&mut members, last.text);
            }
        } else {
            class_text(&mut members, first.text);
        }
        if chars.as_str().starts_with(']') {
            chars.next();
            break;
        }
    }
    if members.is_empty() {
        converted.push_str(if negated {
            r"[\x00-\xFF]"
        } else {
            r"[^\x00-\xFF]"
        });
    } else {
        converted.push('[');
        if negated {
            converted.push('^');
        }
        converted.push_str(&members);
        converted.push(']');
    }
    Ok(())
}

/// Translate POSIX bracket expressions and basic or extended operators into byte-regex syntax.
///
/// # Errors
/// Returns an error for an incomplete escape or an invalid bracket expression.
pub fn translated(pattern: &str, extended: bool) -> io::Result<String> {
    let mut converted = String::new();
    let mut chars = pattern.chars();
    let mut branch_start = true;
    let mut can_repeat = false;
    while let Some(c) = chars.next() {
        if c == '[' {
            bracket_expression(&mut chars, &mut converted, extended)?;
            branch_start = false;
            can_repeat = true;
        } else if extended {
            converted.push(c);
            if c == '\\' {
                converted.push(
                    chars
                        .next()
                        .ok_or_else(|| io::Error::other("incomplete regex escape"))?,
                );
            }
        } else if c == '\\' {
            let escaped = chars
                .next()
                .ok_or_else(|| io::Error::other("incomplete regex escape"))?;
            branch_start = matches!(escaped, '(' | '|');
            let operator = "}()|".contains(escaped) || (can_repeat && "+?{".contains(escaped));
            if operator || matches!(escaped, '/' | '%') {
                converted.push(escaped);
            } else {
                converted.extend(['\\', escaped]);
            }
            can_repeat = !branch_start;
        } else {
            let rest = chars.as_str();
            let branch_end = rest.is_empty() || rest.starts_with(r"\)") || rest.starts_with(r"\|");
            let start_anchor = c == '^' && branch_start;
            if "+?{}()|".contains(c)
                || (c == '*' && !can_repeat)
                || (c == '^' && !branch_start)
                || (c == '$' && !branch_end)
            {
                converted.push('\\');
            }
            converted.push(c);
            can_repeat = !start_anchor;
            branch_start = false;
        }
    }
    Ok(converted)
}

/// Compile a byte-oriented basic regular expression.
///
/// # Errors
///
/// Returns a compilation error for unsupported or malformed expressions.
pub fn basic(pattern: &str) -> io::Result<Regex> {
    RegexBuilder::new(&translated(pattern, false)?)
        .unicode(false)
        .build()
        .map_err(io::Error::other)
}

/// Compile a byte expression whose dot also matches newlines inside an input record.
///
/// # Errors
/// Returns an error when the POSIX pattern cannot be translated or compiled.
pub fn multiline(source: &str, extended: bool, insensitive: bool) -> io::Result<Regex> {
    RegexBuilder::new(&translated(source, extended)?)
        .unicode(false)
        .dot_matches_new_line(true)
        .case_insensitive(insensitive)
        .build()
        .map_err(io::Error::other)
}
