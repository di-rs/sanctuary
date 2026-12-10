use clap::Parser;
use cli_decimal::Number;
use cli_schema::Schema;
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read, Write},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short = 'q', long, help = "Suppress the interactive banner")]
    quiet: bool,
    #[arg(
        value_name = "FILE",
        help = "Program files to evaluate before standard input"
    )]
    files: Vec<PathBuf>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Token<'a> {
    Number(&'a str),
    Name(&'a str),
    Op(char),
    End,
}

fn lex(mut s: &str) -> Result<Vec<Token<'_>>, &'static str> {
    let mut tokens = Vec::new();
    while let Some(c) = s.chars().next() {
        if let Some(rest) = s.strip_prefix("/*") {
            let (_, tail) = rest.split_once("*/").ok_or("unterminated comment")?;
            s = tail;
            continue;
        }
        if let Some(rest) = s.strip_prefix('#') {
            s = rest.trim_start_matches(|c| c != '\n');
            continue;
        }
        let (token, n) = match c {
            '0'..='9' | '.' => {
                let n = s
                    .find(|c: char| !c.is_ascii_digit() && c != '.')
                    .unwrap_or(s.len());
                let word = s.get(..n).ok_or("invalid number")?;
                (Some(Token::Number(word)), n)
            }
            'a'..='z' | '_' => {
                let n = s
                    .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .unwrap_or(s.len());
                let word = s.get(..n).ok_or("invalid identifier")?;
                (Some(Token::Name(word)), n)
            }
            ';' | '\n' => (Some(Token::End), 1),
            '+' | '-' | '*' | '/' | '%' | '^' | '(' | ')' | '=' => (Some(Token::Op(c)), 1),
            v if v.is_ascii_whitespace() => (None, 1),
            _ => return Err("unsupported input character"),
        };
        if let Some(token) = token {
            tokens.push(token);
        }
        s = s.get(n..).ok_or("invalid token boundary")?;
    }
    Ok(tokens)
}

#[derive(Default)]
struct Environment {
    vars: BTreeMap<String, Number>,
    scale: u32,
    last: Number,
}
impl Environment {
    fn get(&self, name: &str) -> Number {
        match name {
            "scale" => self.scale.into(),
            "last" => self.last.clone(),
            _ => self.vars.get(name).cloned().unwrap_or_default(),
        }
    }
    fn assign(&mut self, name: &str, n: Number) -> Result<(), &'static str> {
        match name {
            "scale" => self.scale = n.setting()?,
            "last" => self.last = n,
            "ibase" | "obase" => return Err("only decimal radix is supported"),
            _ => {
                self.vars.insert(name.into(), n);
            }
        }
        Ok(())
    }
    fn run(&mut self, src: &str, out: &mut impl Write) -> Result<bool, Box<dyn std::error::Error>> {
        let src = src.replace("\\\n", "");
        let tokens = lex(&src)?;
        for statement in tokens.split(|t| *t == Token::End).filter(|s| !s.is_empty()) {
            if statement == [Token::Name("quit")] {
                return Ok(false);
            }
            let (store, part) = match statement {
                [Token::Name(n), Token::Op('='), rest @ ..] => (Some(*n), rest),
                _ => (None, statement),
            };
            let mut parser = Expression {
                env: self,
                input: part,
            };
            let result = parser.parse(0, 0)?;
            if !parser.input.is_empty() {
                return Err("unexpected token after expression".into());
            }
            if let Some(name) = store {
                self.assign(name, result)?;
            } else {
                writeln!(out, "{result}")?;
                self.last = result;
            }
        }
        Ok(true)
    }
}
struct Expression<'a, 'b> {
    env: &'a Environment,
    input: &'b [Token<'b>],
}
impl Expression<'_, '_> {
    fn take(&mut self) -> Result<Token<'_>, &'static str> {
        let (next, rest) = self.input.split_first().ok_or("missing operand")?;
        self.input = rest;
        Ok(*next)
    }
    fn close(&mut self) -> Result<(), &'static str> {
        if self.take()? != Token::Op(')') {
            return Err("expected closing parenthesis");
        }
        Ok(())
    }
    fn parse(&mut self, min: u8, depth: u16) -> Result<Number, &'static str> {
        if depth > 256 {
            return Err("expression nesting limit exceeded");
        }
        let child = depth.saturating_add(1);
        let (next, rest) = self.input.split_first().ok_or("missing operand")?;
        self.input = rest;
        let mut left = match next {
            Token::Number(n) => n.parse()?,
            Token::Name(name) if self.input.first() == Some(&Token::Op('(')) => {
                self.take()?;
                let n = self.parse(0, child)?;
                self.close()?;
                match *name {
                    "scale" => n.scale().into(),
                    "length" => n.digits().into(),
                    _ => return Err("unsupported function"),
                }
            }
            Token::Name(name) => self.env.get(name),
            Token::Op('-') => {
                Number::default().apply('-', &self.parse(4, child)?, self.env.scale)?
            }
            Token::Op('(') => {
                let n = self.parse(0, child)?;
                self.close()?;
                n
            }
            _ => return Err("expected an operand"),
        };
        while let Some((Token::Op(op), rest)) = self.input.split_first() {
            let level = match op {
                '+' | '-' => 1,
                '*' | '/' | '%' => 2,
                '^' => 3,
                _ => break,
            };
            if level < min {
                break;
            }
            self.input = rest;
            let rhs = self.parse(
                if *op == '^' {
                    level
                } else {
                    level.saturating_add(1)
                },
                child,
            )?;
            left = left.apply(*op, &rhs, self.env.scale)?;
        }
        Ok(left)
    }
}

fn run(args: Args) -> Result<(), Box<dyn std::error::Error>> {
    let mut env = Environment::default();
    let mut out = io::BufWriter::new(io::stdout().lock());
    for file in args.files {
        if !env.run(&fs::read_to_string(file)?, &mut out)? {
            return Ok(());
        }
    }
    let mut input = String::new();
    io::stdin().read_to_string(&mut input)?;
    env.run(&input, &mut out)?;
    out.flush()?;
    Ok(())
}

fn main() -> ExitCode {
    Args::run(|| match run(Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("bc: {e}");
            ExitCode::FAILURE
        }
    })
}
