use regex::Regex;
use std::{borrow::Cow, cmp::Ordering, io, iter::Peekable, str::Chars};

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}

#[derive(PartialEq, Eq)]
enum Token {
    Atom(String),
    Text(String),
    Pattern(String),
    Operator(String),
    Mark(char),
}

fn delimited(chars: &mut Chars<'_>, delimiter: char) -> io::Result<String> {
    let mut value = String::new();
    while let Some(c) = chars.next() {
        if c == delimiter {
            return Ok(value);
        }
        if c == '\\' {
            let escaped = chars.next().ok_or_else(|| invalid("unfinished escape"))?;
            match (delimiter, escaped) {
                ('"', 'n') => value.push('\n'),
                ('"', 't') => value.push('\t'),
                ('"', 'r') => value.push('\r'),
                ('"', '\\') => value.push('\\'),
                (_, literal) if literal == delimiter => value.push(literal),
                _ => {
                    value.push('\\');
                    value.push(escaped);
                }
            }
        } else {
            value.push(c);
        }
    }
    Err(invalid("unterminated string or regular expression"))
}

fn tokenize(source: &str) -> io::Result<Vec<Token>> {
    let mut chars = source.chars();
    let mut tokens = Vec::new();
    while let Some(c) = chars.next() {
        let token = match c {
            ' ' | '\t' | '\r' => continue,
            '\n' => Token::Mark(';'),
            '{' | '}' | ',' | ';' => Token::Mark(c),
            '"' => Token::Text(delimited(&mut chars, c)?),
            '/' => Token::Pattern(delimited(&mut chars, c)?),
            '<' | '>' | '=' | '!' => {
                let mut op = c.to_string();
                if chars.as_str().starts_with('=') {
                    chars.next();
                    op.push('=');
                }
                Token::Operator(op)
            }
            _ => {
                let stop = |next: char| next.is_whitespace() || "{},;\"/<>=!".contains(next);
                let tail = chars.as_str();
                let part = tail.split(stop).next().unwrap_or_default();
                let mut word = c.to_string();
                word.push_str(part);
                chars = tail.get(part.len()..).unwrap_or_default().chars();
                Token::Atom(word)
            }
        };
        tokens.push(token);
    }
    Ok(tokens)
}

pub struct Record<'a> {
    pub text: &'a str,
    pub fields: Vec<&'a str>,
    pub nr: u64,
    pub fnr: u64,
}

enum Value {
    Record,
    Field(usize),
    Last,
    Count,
    Nr,
    Fnr,
    Number(i64),
    Text(String),
}

impl Value {
    fn parse(token: Option<Token>) -> io::Result<Self> {
        match token {
            Some(Token::Text(s)) => Ok(Self::Text(s)),
            Some(Token::Atom(s)) => match s.as_str() {
                "$0" => Ok(Self::Record),
                "$NF" => Ok(Self::Last),
                "NF" => Ok(Self::Count),
                "NR" => Ok(Self::Nr),
                "FNR" => Ok(Self::Fnr),
                word if let Some(field) = word.strip_prefix('$') => field
                    .parse()
                    .map(Self::Field)
                    .map_err(|_| invalid("expected a field number or $NF")),
                word => word
                    .parse()
                    .map(Self::Number)
                    .map_err(|_| invalid(format!("unsupported expression {word:?}"))),
            },
            _ => Err(invalid(
                "expected a field, variable, integer or quoted string",
            )),
        }
    }

    fn text<'a>(&'a self, record: &'a Record<'_>) -> Cow<'a, str> {
        match self {
            Self::Record | Self::Field(0) => Cow::Borrowed(record.text),
            Self::Field(n) => Cow::Borrowed(
                n.checked_sub(1)
                    .and_then(|i| record.fields.get(i))
                    .copied()
                    .unwrap_or_default(),
            ),
            Self::Last => Cow::Borrowed(record.fields.last().copied().unwrap_or(record.text)),
            Self::Count => Cow::Owned(record.fields.len().to_string()),
            Self::Nr => Cow::Owned(record.nr.to_string()),
            Self::Fnr => Cow::Owned(record.fnr.to_string()),
            Self::Number(n) => Cow::Owned(n.to_string()),
            Self::Text(s) => Cow::Borrowed(s),
        }
    }

    fn ordered(&self, other: &Self, record: &Record<'_>) -> Ordering {
        let lhs = self.text(record);
        let rhs = other.text(record);
        if !matches!(self, Self::Text(_))
            && !matches!(other, Self::Text(_))
            && let (Ok(l), Ok(r)) = (lhs.trim().parse::<f64>(), rhs.trim().parse::<f64>())
            && let Some(order) = l.partial_cmp(&r)
        {
            return order;
        }
        lhs.cmp(&rhs)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Begin,
    Record,
    End,
}

enum When {
    Always,
    Regex(Regex),
    Compare(Value, String, Value),
    Truth(Value),
}

impl When {
    fn matches(&self, record: &Record<'_>) -> bool {
        match self {
            Self::Always => true,
            Self::Regex(regex) => regex.is_match(record.text),
            Self::Compare(l, op, r) => {
                let order = l.ordered(r, record);
                match op.as_str() {
                    "==" => order.is_eq(),
                    "!=" => order.is_ne(),
                    "<" => order.is_lt(),
                    "<=" => order.is_le(),
                    ">" => order.is_gt(),
                    _ => order.is_ge(),
                }
            }
            Self::Truth(value) => {
                let s = value.text(record);
                if matches!(value, Value::Text(_)) {
                    !s.is_empty()
                } else {
                    !s.is_empty() && s.trim().parse::<f64>() != Ok(0.0)
                }
            }
        }
    }
}

pub struct Rule {
    phase: Phase,
    when: When,
    print: Vec<Value>,
}

type Tokens = Peekable<std::vec::IntoIter<Token>>;

fn skip_separators(tokens: &mut Tokens) {
    while tokens.next_if(|t| *t == Token::Mark(';')).is_some() {}
}

fn condition(tokens: &mut Tokens) -> io::Result<When> {
    if let Some(Token::Pattern(pattern)) = tokens.next_if(|t| matches!(t, Token::Pattern(_))) {
        return Regex::new(&pattern)
            .map(When::Regex)
            .map_err(|e| invalid(e.to_string()));
    }
    if matches!(tokens.peek(), Some(Token::Mark('{'))) {
        return Ok(When::Always);
    }
    let left = Value::parse(tokens.next())?;
    if let Some(Token::Operator(op)) = tokens.next_if(|t| matches!(t, Token::Operator(_))) {
        if !matches!(op.as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=") {
            return Err(invalid(format!("unsupported comparison {op:?}")));
        }
        return Ok(When::Compare(left, op, Value::parse(tokens.next())?));
    }
    Ok(When::Truth(left))
}

fn printing(tokens: &mut Tokens) -> io::Result<Vec<Value>> {
    if tokens.next_if(|t| *t == Token::Mark('{')).is_none() {
        return Ok(vec![Value::Record]);
    }
    skip_separators(tokens);
    if tokens
        .next_if(|t| matches!(t,Token::Atom(s) if s == "print"))
        .is_none()
    {
        return Err(invalid("expected print inside action"));
    }
    let mut values = Vec::new();
    if matches!(tokens.peek(), Some(Token::Mark(';' | '}'))) {
        values.push(Value::Record);
    } else {
        loop {
            values.push(Value::parse(tokens.next())?);
            if tokens.next_if(|t| *t == Token::Mark(',')).is_none() {
                break;
            }
        }
    }
    skip_separators(tokens);
    if tokens.next() != Some(Token::Mark('}')) {
        return Err(invalid("expected closing brace"));
    }
    Ok(values)
}

impl Rule {
    pub const fn needs_input(&self) -> bool {
        !matches!(self.phase, Phase::Begin)
    }
}

pub fn parse(source: &str) -> io::Result<Vec<Rule>> {
    let mut tokens = tokenize(source)?.into_iter().peekable();
    let mut rules = Vec::new();
    skip_separators(&mut tokens);
    while tokens.peek().is_some() {
        let phase = match tokens.peek() {
            Some(Token::Atom(s)) if s == "BEGIN" => Phase::Begin,
            Some(Token::Atom(s)) if s == "END" => Phase::End,
            _ => Phase::Record,
        };
        let when = if phase == Phase::Record {
            condition(&mut tokens)?
        } else {
            tokens.next();
            if tokens.peek() != Some(&Token::Mark('{')) {
                return Err(invalid("BEGIN or END requires an action"));
            }
            When::Always
        };
        rules.push(Rule {
            phase,
            when,
            print: printing(&mut tokens)?,
        });
        skip_separators(&mut tokens);
    }
    Ok(rules)
}

pub fn emit(
    rules: &[Rule],
    phase: Phase,
    record: &Record<'_>,
    separator: &str,
    out: &mut impl io::Write,
) -> io::Result<()> {
    for rule in rules
        .iter()
        .filter(|r| r.phase == phase && r.when.matches(record))
    {
        for (i, value) in rule.print.iter().enumerate() {
            if i > 0 {
                out.write_all(separator.as_bytes())?;
            }
            out.write_all(value.text(record).as_bytes())?;
        }
        out.write_all(b"\n")?;
    }
    Ok(())
}
