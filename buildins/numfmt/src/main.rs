use clap::{Parser, ValueEnum};
use cli_schema::Schema;
use std::{
    ffi::OsString,
    io::{self, BufRead, Write},
    process::ExitCode,
};

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum FromUnit {
    None,
    Auto,
    Si,
    Iec,
    IecI,
}
#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum ToUnit {
    None,
    Si,
    Iec,
    IecI,
}
#[derive(Clone, Copy, ValueEnum)]
enum Round {
    Up,
    Down,
    FromZero,
    TowardsZero,
    Nearest,
}

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        long,
        value_enum,
        default_value = "none",
        help = "Interpret unit suffixes in input"
    )]
    from: FromUnit,
    #[arg(long, value_enum, default_value = "none", help = "Choose output units")]
    to: ToUnit,
    #[arg(
        long,
        value_enum,
        default_value = "from-zero",
        help = "Round scaled values"
    )]
    round: Round,
    #[arg(
        long,
        default_value = "",
        help = "Strip an optional input suffix and add it to output"
    )]
    suffix: String,
    #[arg(
        short = 'z',
        long = "zero-terminated",
        help = "Separate input and output records with NUL"
    )]
    zero: bool,
    #[arg(
        value_name = "NUMBER",
        allow_negative_numbers = true,
        help = "Numbers to convert; default reads stdin"
    )]
    numbers: Vec<OsString>,
}

const fn divided(n: u128, d: u128, negative: bool, mode: Round) -> u128 {
    let whole = n.div_euclid(d);
    let rem = n.rem_euclid(d);
    let increment = match mode {
        Round::FromZero => rem != 0,
        Round::TowardsZero => false,
        Round::Up => !negative && rem != 0,
        Round::Down => negative && rem != 0,
        Round::Nearest => rem >= d.saturating_sub(rem),
    };
    whole.saturating_add(if increment { 1 } else { 0 })
}

fn product(a: u128, b: u128) -> io::Result<u128> {
    a.checked_mul(b)
        .ok_or_else(|| io::Error::other("number exceeds decimal precision"))
}

struct Decimal {
    n: u128,
    d: u128,
    digits: usize,
    negative: bool,
    scaled: bool,
}

impl Args {
    fn parse_decimal(&self, source: &str) -> io::Result<Decimal> {
        let source = source.strip_suffix(&self.suffix).unwrap_or(source);
        let unsigned = source
            .strip_prefix('-')
            .or_else(|| source.strip_prefix('+'))
            .unwrap_or(source);
        let end = unsigned
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(unsigned.len());
        let (number, suffix) = unsigned.split_at(end);
        let (integer, fraction) = number.split_once('.').unwrap_or((number, ""));
        if integer.is_empty() && fraction.is_empty() {
            return Err(io::Error::other("missing digits"));
        }
        let digits = fraction.len();
        let d = 10_u128
            .checked_pow(u32::try_from(digits).map_err(io::Error::other)?)
            .ok_or_else(|| io::Error::other("too many fractional digits"))?;
        let mut n = format!("{integer}{fraction}")
            .parse::<u128>()
            .map_err(io::Error::other)?;
        if !suffix.is_empty() {
            let bytes = suffix.as_bytes();
            let (&letter, tail) = bytes
                .split_first()
                .ok_or_else(|| io::Error::other("invalid suffix"))?;
            let power = b"KMGTPEZYRQ"
                .iter()
                .position(|b| *b == letter || (*b == b'K' && letter == b'k'))
                .ok_or_else(|| io::Error::other("invalid unit suffix"))?
                .saturating_add(1);
            let base: u128 = match (self.from, tail) {
                (FromUnit::Auto | FromUnit::Si, b"") => 1000,
                (FromUnit::Iec, b"") | (FromUnit::Auto | FromUnit::IecI, b"i") => 1024,
                _ => return Err(io::Error::other("unit suffix does not match --from")),
            };
            n = product(n, base.pow(u32::try_from(power).map_err(io::Error::other)?))?;
        }
        Ok(Decimal {
            n,
            d,
            digits,
            negative: source.starts_with('-') && n != 0,
            scaled: !suffix.is_empty(),
        })
    }

    fn convert(&self, source: &str) -> io::Result<String> {
        let Decimal {
            n,
            d,
            digits,
            negative,
            scaled,
        } = self.parse_decimal(source)?;
        let sign = if negative { "-" } else { "" };
        let suffix = &self.suffix;
        if self.to == ToUnit::None {
            if scaled || digits == 0 {
                return Ok(format!(
                    "{sign}{}{suffix}",
                    divided(n, d, negative, self.round)
                ));
            }
            let fraction = n.rem_euclid(d);
            return Ok(format!(
                "{sign}{}.{fraction:0digits$}{suffix}",
                n.div_euclid(d)
            ));
        }
        let base: u128 = if self.to == ToUnit::Si { 1000 } else { 1024 };
        let mut unit = 0;
        let mut denominator = d;
        loop {
            let small = n.div_euclid(denominator) < 10;
            let factor = if small { 10 } else { 1 };
            let rounded = divided(product(n, factor)?, denominator, negative, self.round);
            if rounded >= product(base, factor)? {
                denominator = product(denominator, base)?;
                unit = usize::saturating_add(unit, 1);
                continue;
            }
            let symbol = b" kMGTPEZYRQ"
                .get(unit)
                .copied()
                .ok_or_else(|| io::Error::other("number exceeds supported units"))?;
            let unit_text = if unit == 0 {
                String::new()
            } else {
                let letter = if self.to == ToUnit::Si {
                    symbol
                } else {
                    symbol.to_ascii_uppercase()
                };
                format!(
                    "{}{}",
                    char::from(letter),
                    if self.to == ToUnit::IecI { "i" } else { "" }
                )
            };
            if unit > 0 && small && rounded < 100 {
                return Ok(format!(
                    "{sign}{}.{:01}{unit_text}{suffix}",
                    rounded.div_euclid(10),
                    rounded.rem_euclid(10)
                ));
            }
            let value = if small {
                let integer = rounded.div_euclid(10);
                let rest = rounded.rem_euclid(10);
                integer.saturating_add(u128::from(
                    rest > 5 || (rest == 5 && !integer.is_multiple_of(2)),
                ))
            } else {
                rounded
            };
            let sign = if rounded == 0 { "" } else { sign };
            return Ok(format!("{sign}{value}{unit_text}{suffix}"));
        }
    }
}

const fn field_separator(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n')
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let sep = if args.zero { 0 } else { b'\n' };
        let mut out = io::BufWriter::new(io::stdout().lock());
        let mut record = |source: &[u8], terminated: bool| -> io::Result<()> {
            let start = source
                .iter()
                .take_while(|&&byte| field_separator(byte))
                .count();
            let (_, tail) = source.split_at(start);
            let end = tail
                .iter()
                .position(|&byte| field_separator(byte))
                .unwrap_or(tail.len());
            let (value, rest) = tail.split_at(end);
            let formatted = args.convert(std::str::from_utf8(value).map_err(io::Error::other)?)?;
            let width = if start == 0 {
                0
            } else {
                start.saturating_add(value.len())
            };
            write!(out, "{formatted:>width$}")?;
            for run in rest.chunk_by(|a, b| field_separator(*a) == field_separator(*b)) {
                if let Some((&first, remaining)) = run.split_first()
                    && field_separator(first)
                {
                    out.write_all(b" ")?;
                    out.write_all(remaining)?;
                } else {
                    out.write_all(run)?;
                }
            }
            if terminated {
                out.write_all(&[sep])?;
            }
            Ok(())
        };
        if args.numbers.is_empty() {
            let mut input = io::stdin().lock();
            let mut buffer = Vec::new();
            while input.read_until(sep, &mut buffer)? > 0 {
                let content = buffer.strip_suffix(&[sep]).unwrap_or(&buffer);
                record(content, content.len() != buffer.len())?;
                buffer.clear();
            }
        } else {
            for number in &args.numbers {
                record(number.as_encoded_bytes(), true)?;
            }
        }
        out.flush()?;
        Ok(ExitCode::SUCCESS)
    })
}
