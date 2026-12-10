use crate::substitution::Pattern;
use regex::bytes::{Regex, RegexBuilder};
use regex_automata::{Input, util::iter::Searcher};
use std::{io, iter::Peekable, str::Chars};

enum Address {
    Number(usize),
    Last,
    Search(Regex),
}

impl Address {
    fn matches(
        &self,
        number: usize,
        last: &mut impl FnMut() -> io::Result<bool>,
        text: &[u8],
    ) -> io::Result<bool> {
        match self {
            Self::Number(n) => Ok(number == *n),
            Self::Last => last(),
            Self::Search(re) => Ok(re.is_match(text)),
        }
    }
}

enum Action {
    Print,
    Delete,
    Quit,
    Number,
    Hold,
    Get,
    Swap,
    Substitute {
        pattern: Box<Pattern>,
        replacement: Vec<Replacement>,
        occurrence: usize,
        global: bool,
        print: bool,
    },
}

pub struct Instruction {
    first: Option<Address>,
    end: Option<Address>,
    active: bool,
    invert: bool,
    action: Action,
}

fn expression(source: &str, extended: bool, insensitive: bool) -> io::Result<Regex> {
    RegexBuilder::new(&cli_regex::sed_pattern(source, extended)?)
        .unicode(false)
        .dot_matches_new_line(true)
        .case_insensitive(insensitive)
        .build()
        .map_err(io::Error::other)
}

#[derive(Clone, Copy)]
enum Segment {
    Pattern,
    Replacement,
}

fn bracket(chars: &mut Peekable<Chars<'_>>, text: &mut String) -> io::Result<()> {
    for leading in ['^', ']'] {
        if chars.next_if_eq(&leading).is_some() {
            text.push(leading);
        }
    }
    let mut member = None;
    while let Some(ch) = chars.next() {
        text.push(ch);
        if let Some(marker) = member {
            if ch == marker && chars.next_if_eq(&']').is_some() {
                text.push(']');
                member = None;
            }
        } else if ch == ']' {
            return Ok(());
        } else if ch == '['
            && let Some(marker) = chars.next_if(|c| matches!(c, ':' | '=' | '.'))
        {
            text.push(marker);
            member = Some(marker);
        }
    }
    Err(io::Error::other("unterminated bracket expression"))
}

fn segment(chars: &mut Peekable<Chars<'_>>, delimiter: char, kind: Segment) -> io::Result<String> {
    let mut text = String::new();
    while let Some(ch) = chars.next() {
        if ch == delimiter {
            return Ok(text);
        }
        if ch == '\\' {
            let next = chars
                .next()
                .ok_or_else(|| io::Error::other("unterminated escape"))?;
            if next != delimiter || (next == '&' && matches!(kind, Segment::Replacement)) {
                text.push('\\');
            }
            text.push(next);
        } else {
            text.push(ch);
            if ch == '[' && matches!(kind, Segment::Pattern) {
                bracket(chars, &mut text)?;
            }
        }
    }
    Err(io::Error::other("unterminated delimited expression"))
}

fn address(chars: &mut Peekable<Chars<'_>>, extended: bool) -> io::Result<Option<Address>> {
    match chars.peek() {
        Some('$') => {
            chars.next();
            Ok(Some(Address::Last))
        }
        Some('/') => {
            chars.next();
            Ok(Some(Address::Search(expression(
                &segment(chars, '/', Segment::Pattern)?,
                extended,
                false,
            )?)))
        }
        Some('0'..='9') => {
            let mut digits = String::new();
            while let Some(ch) = chars.next_if(char::is_ascii_digit) {
                digits.push(ch);
            }
            let n = digits.parse().map_err(io::Error::other)?;
            if n == 0 {
                return Err(io::Error::other("line numbers start at one"));
            }
            Ok(Some(Address::Number(n)))
        }
        _ => Ok(None),
    }
}

fn substitute(chars: &mut Peekable<Chars<'_>>, extended: bool) -> io::Result<Action> {
    let delimiter = chars
        .next()
        .filter(|c| *c != '\n' && *c != '\\')
        .ok_or_else(|| io::Error::other("invalid substitution delimiter"))?;
    let source = segment(chars, delimiter, Segment::Pattern)?;
    let replacement = segment(chars, delimiter, Segment::Replacement)?.into_bytes();
    if source.is_empty() {
        return Err(io::Error::other("empty substitution pattern"));
    }
    let mut global = false;
    let mut print = false;
    let mut ignore = false;
    let mut count = String::new();
    while let Some(ch) = chars.next_if(|c| !c.is_whitespace() && *c != ';') {
        match ch {
            'g' => global = true,
            'p' => print = true,
            'I' | 'i' => ignore = true,
            '0'..='9' => count.push(ch),
            _ => return Err(io::Error::other("unsupported substitution flag")),
        }
    }
    let occurrence = if count.is_empty() {
        1
    } else {
        count.parse().map_err(io::Error::other)?
    };
    if occurrence == 0 {
        return Err(io::Error::other("substitution count must be positive"));
    }
    let expression = expression(&source, extended, ignore)?;
    let replacement = replacement_parts(&replacement, expression.captures_len())?;
    Ok(Action::Substitute {
        pattern: Box::new(Pattern::new(expression, ignore)?),
        replacement,
        occurrence,
        global,
        print,
    })
}

pub fn compile(source: &str, extended: bool) -> io::Result<Vec<Instruction>> {
    let mut chars = source.chars().peekable();
    let mut program = Vec::new();
    loop {
        while chars.next_if(|c| c.is_whitespace() || *c == ';').is_some() {}
        if chars.peek().is_none() {
            return Ok(program);
        }
        if chars.next_if_eq(&'#').is_some() {
            for c in chars.by_ref() {
                if c == '\n' {
                    break;
                }
            }
            continue;
        }
        let first = address(&mut chars, extended)?;
        let end = if chars.next_if_eq(&',').is_some() {
            Some(
                address(&mut chars, extended)?
                    .ok_or_else(|| io::Error::other("missing range end"))?,
            )
        } else {
            None
        };
        while chars.next_if(|c| matches!(c, ' ' | '\t')).is_some() {}
        let invert = chars.next_if_eq(&'!').is_some();
        while chars.next_if(|c| matches!(c, ' ' | '\t')).is_some() {}
        let action = match chars.next() {
            Some('p') => Action::Print,
            Some('d') => Action::Delete,
            Some('q') => Action::Quit,
            Some('=') => Action::Number,
            Some('h') => Action::Hold,
            Some('g') => Action::Get,
            Some('x') => Action::Swap,
            Some('s') => substitute(&mut chars, extended)?,
            _ => return Err(io::Error::other("unsupported or missing sed command")),
        };
        if chars
            .peek()
            .is_some_and(|c| !c.is_whitespace() && *c != ';')
        {
            return Err(io::Error::other("expected command separator"));
        }
        program.push(Instruction {
            first,
            end,
            active: false,
            invert,
            action,
        });
    }
}

enum Replacement {
    Byte(u8),
    Group(u8),
}

fn replacement_parts(bytes: &[u8], groups: usize) -> io::Result<Vec<Replacement>> {
    let mut parts = Vec::new();
    let mut iter = bytes.iter().copied();
    while let Some(byte) = iter.next() {
        let part = match byte {
            b'&' => Replacement::Group(0),
            b'\\' => match iter.next() {
                Some(digit @ b'0'..=b'9') => {
                    let index = digit.saturating_sub(b'0');
                    if usize::from(index) >= groups {
                        return Err(io::Error::other(format!(
                            "invalid reference \\{index} in substitution replacement"
                        )));
                    }
                    Replacement::Group(index)
                }
                Some(b'n') => Replacement::Byte(b'\n'),
                Some(b't') => Replacement::Byte(b'\t'),
                Some(b'r') => Replacement::Byte(b'\r'),
                Some(escaped) => Replacement::Byte(escaped),
                None => Replacement::Byte(b'\\'),
            },
            ordinary => Replacement::Byte(ordinary),
        };
        parts.push(part);
    }
    Ok(parts)
}

fn expansion(parts: &[Replacement], pattern: &Pattern, text: &[u8], out: &mut Vec<u8>) {
    for part in parts {
        match *part {
            Replacement::Byte(byte) => out.push(byte),
            Replacement::Group(index) => {
                if let Some(group) = pattern
                    .group(usize::from(index))
                    .and_then(|range| text.get(range))
                {
                    out.extend_from_slice(group);
                }
            }
        }
    }
}

impl Instruction {
    pub const fn reset(&mut self) {
        self.active = false;
    }

    fn selected(
        &mut self,
        number: usize,
        last: &mut impl FnMut() -> io::Result<bool>,
        text: &[u8],
    ) -> io::Result<bool> {
        let entered = !self.active;
        let selected = self.active
            || match &self.first {
                Some(address) => address.matches(number, last, text)?,
                None => true,
            };
        if selected && let Some(end) = &self.end {
            self.active = match end {
                Address::Number(n) => number < *n,
                Address::Last => !last()?,
                Address::Search(_) => entered || !end.matches(number, last, text)?,
            };
        }
        Ok(selected != self.invert)
    }
}

#[derive(Clone)]
pub struct Space {
    pub bytes: Vec<u8>,
    pub terminated: bool,
}

impl Space {
    pub const fn empty() -> Self {
        Self {
            bytes: Vec::new(),
            terminated: true,
        }
    }
}

pub enum Flow {
    Continue,
    Delete,
    Quit,
}

pub fn run(
    program: &mut [Instruction],
    number: usize,
    last: &mut impl FnMut() -> io::Result<bool>,
    text: &mut Space,
    hold: &mut Space,
    emit: &mut impl FnMut(&[u8], bool) -> io::Result<()>,
) -> io::Result<Flow> {
    for inst in program {
        if !inst.selected(number, last, &text.bytes)? {
            continue;
        }
        match &mut inst.action {
            Action::Print => emit(&text.bytes, text.terminated)?,
            Action::Number => emit(number.to_string().as_bytes(), true)?,
            Action::Delete => return Ok(Flow::Delete),
            Action::Quit => return Ok(Flow::Quit),
            Action::Hold => hold.clone_from(text),
            Action::Get => text.clone_from(hold),
            Action::Swap => std::mem::swap(text, hold),
            Action::Substitute {
                pattern,
                replacement,
                occurrence,
                global,
                print,
            } => {
                let mut result = Vec::new();
                let mut start = 0;
                let mut changed = false;
                let mut search = Searcher::new(Input::new(text.bytes.as_slice()));
                let mut count = 0usize;
                while let Some(m) = search.advance(|input| Ok(pattern.find(input))) {
                    count = count.saturating_add(1);
                    if count < *occurrence {
                        continue;
                    }
                    if let Some(prefix) = text.bytes.get(start..m.start()) {
                        result.extend_from_slice(prefix);
                    }
                    expansion(replacement, pattern, &text.bytes, &mut result);
                    start = m.end();
                    changed = true;
                    if !*global {
                        break;
                    }
                }
                if changed {
                    if let Some(tail) = text.bytes.get(start..) {
                        result.extend_from_slice(tail);
                    }
                    text.bytes = result;
                    if *print {
                        emit(&text.bytes, text.terminated)?;
                    }
                }
            }
        }
    }
    Ok(Flow::Continue)
}
