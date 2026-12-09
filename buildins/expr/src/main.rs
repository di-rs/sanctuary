use clap::Parser;
use cli_schema::Schema;
use num_bigint::BigInt;
use std::{
    cmp::Ordering,
    ffi::OsString,
    io::{self, Write},
    os::unix::ffi::OsStrExt,
    process::ExitCode,
    str::FromStr,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        required = true,
        trailing_var_arg = true,
        allow_hyphen_values = true,
        value_name = "TOKEN",
        help = "Expression tokens, supplied as separate shell arguments"
    )]
    tokens: Vec<OsString>,
}

fn integer(value: &[u8]) -> Option<BigInt> {
    let digits = value.strip_prefix(b"-").unwrap_or(value);
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    BigInt::from_str(std::str::from_utf8(value).ok()?).ok()
}
fn truth(value: &[u8]) -> bool {
    let digits = value.strip_prefix(b"-").unwrap_or(value);
    !value.is_empty() && (digits.is_empty() || !digits.iter().all(|b| *b == b'0'))
}
fn number(n: usize) -> Vec<u8> {
    n.to_string().into_bytes()
}
fn boolean(value: bool) -> Vec<u8> {
    vec![if value { b'1' } else { b'0' }]
}

fn match_text(text: &[u8], source: &[u8]) -> io::Result<Vec<u8>> {
    let re = cli_regex::basic(std::str::from_utf8(source).map_err(io::Error::other)?)?;
    let caps = re
        .captures(text)
        .filter(|c| c.get(0).is_some_and(|m| m.start() == 0));
    if re.captures_len() > 1 {
        Ok(caps
            .and_then(|c| c.get(1))
            .map_or_else(Vec::new, |m| m.as_bytes().to_vec()))
    } else {
        Ok(number(caps.and_then(|c| c.get(0)).map_or(0, |m| m.len())))
    }
}

#[expect(
    clippy::arithmetic_side_effects,
    reason = "BigInt has arbitrary precision and both division operations reject zero below"
)]
fn op(left: Vec<u8>, operator: &[u8], right: Vec<u8>) -> io::Result<Vec<u8>> {
    Ok(match operator {
        b"|" => {
            if truth(&left) {
                left
            } else if truth(&right) {
                right
            } else {
                boolean(false)
            }
        }
        b"&" => {
            if truth(&left) && truth(&right) {
                left
            } else {
                boolean(false)
            }
        }
        b":" => match_text(&left, &right)?,
        b"=" | b"==" | b"!=" | b"<" | b">" | b"<=" | b">=" => {
            let order = integer(&left)
                .zip(integer(&right))
                .map_or_else(|| left.cmp(&right), |(a, b)| a.cmp(&b));
            boolean(match operator {
                b"=" | b"==" => order == Ordering::Equal,
                b"!=" => order != Ordering::Equal,
                b"<" => order == Ordering::Less,
                b">" => order == Ordering::Greater,
                b"<=" => order != Ordering::Greater,
                _ => order != Ordering::Less,
            })
        }
        _ => {
            let (a, b) = integer(&left)
                .zip(integer(&right))
                .ok_or_else(|| io::Error::other("non-integer operand"))?;
            if matches!(operator, b"/" | b"%") && b == BigInt::from(0) {
                return Err(io::Error::other("division by zero"));
            }
            let result = match operator {
                b"+" => a + b,
                b"-" => a - b,
                b"*" => a * b,
                b"/" => a / b,
                b"%" => a % b,
                _ => return Err(io::Error::other("invalid operator")),
            };
            result.to_string().into_bytes()
        }
    })
}

const fn priority(token: &[u8]) -> u8 {
    match token {
        b"|" => 1,
        b"&" => 2,
        b"=" | b"==" | b"!=" | b"<" | b"<=" | b">" | b">=" => 3,
        b"+" | b"-" => 4,
        b"*" | b"/" | b"%" => 5,
        b":" => 6,
        _ => 0,
    }
}

struct Tokens<'a>(&'a [OsString]);
impl Tokens<'_> {
    fn take(&mut self) -> io::Result<&[u8]> {
        let (token, rest) = self
            .0
            .split_first()
            .ok_or_else(|| io::Error::other("missing operand"))?;
        self.0 = rest;
        Ok(token.as_bytes())
    }
    fn atom(&mut self, active: bool, depth: u8) -> io::Result<Vec<u8>> {
        if depth > 128 {
            return Err(io::Error::other("expression nesting exceeds 128"));
        }
        let token = self.take()?.to_vec();
        let child = depth.saturating_add(1);
        match token.as_slice() {
            b"(" => {
                let result = self.expression(1, active, child)?;
                if self.take()? != b")" {
                    return Err(io::Error::other("missing closing parenthesis"));
                }
                Ok(result)
            }
            b"+" => Ok(self.take()?.to_vec()),
            b")" => Err(io::Error::other("unexpected closing parenthesis")),
            b"length" => Ok(number(self.atom(active, child)?.len())),
            b"match" | b"index" => {
                let a = self.atom(active, child)?;
                let b = self.atom(active, child)?;
                if !active {
                    return Ok(Vec::new());
                }
                if token == b"match" {
                    match_text(&a, &b)
                } else {
                    Ok(number(
                        a.iter()
                            .position(|byte| b.contains(byte))
                            .map_or(0, |i| i.saturating_add(1)),
                    ))
                }
            }
            b"substr" => {
                let text = self.atom(active, child)?;
                let from = self.atom(active, child)?;
                let length = self.atom(active, child)?;
                let n = integer(&from)
                    .and_then(|n| usize::try_from(n).ok())
                    .and_then(|n| n.checked_sub(1));
                let count = integer(&length)
                    .and_then(|n| usize::try_from(n).ok())
                    .unwrap_or(0);
                Ok(
                    n.and_then(|start| {
                        text.get(start..start.saturating_add(count).min(text.len()))
                    })
                    .unwrap_or_default()
                    .to_vec(),
                )
            }
            _ => Ok(token),
        }
    }

    fn expression(&mut self, min: u8, active: bool, depth: u8) -> io::Result<Vec<u8>> {
        let mut value = self.atom(active, depth)?;
        while let Some(next) = self.0.first() {
            let rank = priority(next.as_bytes());
            if rank < min {
                break;
            }
            let operator = self.take()?.to_vec();
            let evaluate = active
                && !(operator == b"|" && truth(&value) || operator == b"&" && !truth(&value));
            let rhs = self.expression(rank.saturating_add(1), evaluate, depth.saturating_add(1))?;
            if active {
                value = op(value, &operator, rhs)?;
            }
        }
        Ok(value)
    }
}

fn main() -> ExitCode {
    Args::run(|| {
        let args = Args::parse();
        let mut tokens = Tokens(&args.tokens);
        let result = (|| -> io::Result<bool> {
            let result = tokens.expression(1, true, 0)?;
            if !tokens.0.is_empty() {
                return Err(io::Error::other("unexpected argument"));
            }
            let mut out = io::stdout().lock();
            out.write_all(&result)?;
            out.write_all(b"\n")?;
            Ok(truth(&result))
        })();
        match result {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::FAILURE,
            Err(error) => {
                eprintln!("expr: {error}");
                ExitCode::from(2)
            }
        }
    })
}
