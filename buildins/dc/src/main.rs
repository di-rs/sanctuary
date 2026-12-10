use clap::Parser;
use cli_decimal::Number;
use cli_schema::Schema;
use std::{
    collections::BTreeMap,
    fmt, fs,
    io::{self, Read, Write},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'e',
        long = "expression",
        value_name = "SCRIPT",
        help = "Evaluate a stack program before reading files"
    )]
    expressions: Vec<String>,
    #[arg(value_name = "FILE", help = "Program files or - for standard input")]
    files: Vec<PathBuf>,
}

#[derive(Clone)]
enum Value {
    Num(Number),
    Text(String),
}
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Num(n) => n.fmt(f),
            Self::Text(s) => f.write_str(s),
        }
    }
}
impl Value {
    fn number(self) -> Result<Number, &'static str> {
        match self {
            Self::Num(n) => Ok(n),
            Self::Text(_) => Err("expected numeric operand"),
        }
    }
}

#[derive(Default)]
struct Calculator {
    stack: Vec<Value>,
    registers: BTreeMap<char, Vec<Value>>,
    scale: u32,
}

fn bracketed(chars: &mut impl Iterator<Item = char>) -> Result<String, &'static str> {
    let mut s = String::new();
    let mut nesting = 1usize;
    loop {
        let c = chars.next().ok_or("unterminated string")?;
        match c {
            '[' => nesting = nesting.saturating_add(1),
            ']' => {
                nesting = nesting.saturating_sub(1);
                if nesting == 0 {
                    break;
                }
            }
            _ => (),
        }
        s.push(c);
    }
    Ok(s)
}

impl Calculator {
    fn pop(&mut self) -> Result<Value, &'static str> {
        self.stack.pop().ok_or("stack empty")
    }
    fn top(&self) -> Result<&Value, &'static str> {
        self.stack.last().ok_or("stack empty")
    }
    fn register(&mut self, c: char, name: char) -> Result<(), &'static str> {
        if matches!(c, 's' | 'S') {
            let v = self.pop()?;
            let reg = self.registers.entry(name).or_default();
            if c == 's' {
                reg.pop();
            }
            reg.push(v);
        } else {
            let reg = self.registers.entry(name).or_default();
            let v = if c == 'L' {
                reg.pop().ok_or("register empty")?
            } else {
                reg.last()
                    .cloned()
                    .unwrap_or_else(|| Value::Num(Number::default()))
            };
            self.stack.push(v);
        }
        Ok(())
    }
    fn execute(
        &mut self,
        script: &str,
        out: &mut impl Write,
        depth: u8,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        if depth > 64 {
            return Err("macro nesting limit exceeded".into());
        }
        let mut chars = script.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '0'..='9' | '_' | '.' => {
                    let mut n = String::from(c);
                    while let Some(v) = chars.next_if(|v| v.is_ascii_digit() || *v == '.') {
                        n.push(v);
                    }
                    self.stack.push(Value::Num(n.parse()?));
                }
                '[' => self.stack.push(Value::Text(bracketed(&mut chars)?)),
                '+' | '-' | '*' | '/' | '%' | '^' | '~' => {
                    let b = self.pop()?.number()?;
                    let a = self.pop()?.number()?;
                    if c == '~' {
                        self.stack.push(Value::Num(a.apply('/', &b, self.scale)?));
                        self.stack.push(Value::Num(a.apply('%', &b, self.scale)?));
                    } else {
                        self.stack.push(Value::Num(a.apply(c, &b, self.scale)?));
                    }
                }
                'p' => writeln!(out, "{}", self.top()?)?,
                'n' => write!(out, "{}", self.pop()?)?,
                'f' => {
                    for v in self.stack.iter().rev() {
                        writeln!(out, "{v}")?;
                    }
                }
                'c' => self.stack.clear(),
                'd' => self.stack.push(self.top()?.clone()),
                'r' => {
                    let b = self.pop()?;
                    let a = self.pop()?;
                    self.stack.push(b);
                    self.stack.push(a);
                }
                'z' => self
                    .stack
                    .push(Value::Num(u32::try_from(self.stack.len())?.into())),
                'k' => self.scale = self.pop()?.number()?.setting()?,
                'K' => self.stack.push(Value::Num(self.scale.into())),
                'X' | 'Z' => {
                    let v = self.pop()?;
                    let n = match v {
                        Value::Num(n) => {
                            if c == 'X' {
                                n.scale()
                            } else {
                                n.digits()
                            }
                        }
                        Value::Text(s) => {
                            if c == 'X' {
                                0
                            } else {
                                u32::try_from(s.len())?
                            }
                        }
                    };
                    self.stack.push(Value::Num(n.into()));
                }
                's' | 'S' | 'l' | 'L' => {
                    self.register(c, chars.next().ok_or("expected register")?)?;
                }
                'x' => match self.pop()? {
                    Value::Text(s) => {
                        if !self.execute(&s, out, depth.saturating_add(1))? {
                            return Ok(false);
                        }
                    }
                    v @ Value::Num(_) => self.stack.push(v),
                },
                'q' => return Ok(false),
                '#' => {
                    for v in chars.by_ref() {
                        if v == '\n' {
                            break;
                        }
                    }
                }
                v if v.is_ascii_whitespace() => (),
                _ => return Err(format!("unsupported instruction {c:?}").into()),
            }
        }
        Ok(true)
    }
}

fn read_input() -> io::Result<String> {
    let mut s = String::new();
    io::stdin().read_to_string(&mut s)?;
    Ok(s)
}

fn run(args: Args) -> Result<(), Box<dyn std::error::Error>> {
    let mut calc = Calculator::default();
    let mut out = io::BufWriter::new(io::stdout().lock());
    let stdin = args.files.is_empty() && args.expressions.is_empty();
    for expr in args.expressions {
        if !calc.execute(&expr, &mut out, 0)? {
            return Ok(());
        }
    }
    for file in args.files {
        let s = if file.as_os_str() == "-" {
            read_input()?
        } else {
            fs::read_to_string(file)?
        };
        if !calc.execute(&s, &mut out, 0)? {
            return Ok(());
        }
    }
    if stdin {
        calc.execute(&read_input()?, &mut out, 0)?;
    }
    out.flush()?;
    Ok(())
}

fn main() -> ExitCode {
    Args::run(|| match run(Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("dc: {e}");
            ExitCode::FAILURE
        }
    })
}
