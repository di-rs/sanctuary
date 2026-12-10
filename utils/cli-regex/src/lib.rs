#![doc = include_str!("../README.md")]

use regex::bytes::{Regex, RegexBuilder};
use std::io;

struct BracketMember<'a> {
    text: &'a str,
    range_endpoint: bool,
}

fn bracket_member<'a>(chars: &mut std::str::Chars<'a>) -> io::Result<BracketMember<'a>> {
    let source = chars.as_str();
    let first = chars
        .next()
        .ok_or_else(|| io::Error::other("unclosed bracket expression"))?;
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

fn bracket_expression(chars: &mut std::str::Chars<'_>, converted: &mut String) -> io::Result<()> {
    let negated = chars.as_str().starts_with('^');
    if negated {
        chars.next();
    }
    let mut members = String::new();
    loop {
        let first = bracket_member(chars)?;
        if let Some(after_dash) = chars.as_str().strip_prefix('-')
            && !after_dash.starts_with(']')
            && !after_dash.is_empty()
        {
            chars.next();
            let last = bracket_member(chars)?;
            if !first.range_endpoint || !last.range_endpoint {
                return Err(io::Error::other("invalid bracket range endpoint"));
            }
            if first.text <= last.text {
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

/// Compile a byte-oriented basic regular expression.
///
/// # Errors
///
/// Returns a compilation error for unsupported or malformed expressions.
pub fn basic(pattern: &str) -> io::Result<Regex> {
    let mut converted = String::new();
    let mut chars = pattern.chars();
    let mut branch_start = true;
    let mut can_repeat = false;
    while let Some(c) = chars.next() {
        if c == '[' {
            bracket_expression(&mut chars, &mut converted)?;
            branch_start = false;
            can_repeat = true;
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
    RegexBuilder::new(&converted)
        .unicode(false)
        .build()
        .map_err(io::Error::other)
}
