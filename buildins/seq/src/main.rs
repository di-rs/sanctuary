use clap::Parser;
use cli_schema::Schema;
use std::{
    ffi::OsString,
    io::{self, Write},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short,
        long,
        default_value = "\n",
        help = "Separate successive values with these bytes"
    )]
    separator: OsString,
    #[arg(
        short = 'w',
        long,
        help = "Pad numbers to equal width with leading zeroes"
    )]
    equal_width: bool,
    #[arg(required = true, num_args = 1..=3, allow_hyphen_values = true, value_name = "NUMBER", help = "LAST, FIRST LAST or FIRST INCREMENT LAST")]
    numbers: Vec<String>,
}

struct Decimal {
    coefficient: i128,
    precision: u32,
    integer_width: usize,
    negative_zero: bool,
}

impl Decimal {
    fn parse(text: &str) -> Option<Self> {
        let unsigned = text.strip_prefix(['-', '+']).unwrap_or(text);
        let (unsigned, exponent) =
            if let Some((mantissa, exponent)) = unsigned.split_once(['e', 'E']) {
                (mantissa, exponent.parse::<i32>().ok()?)
            } else {
                (unsigned, 0)
            };
        let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
        if whole.is_empty() && fraction.is_empty()
            || !whole
                .bytes()
                .chain(fraction.bytes())
                .all(|n| n.is_ascii_digit())
        {
            return None;
        }
        let digits = whole
            .bytes()
            .chain(fraction.bytes())
            .try_fold(0_i128, |n, digit| {
                let digit = i128::from(digit.saturating_sub(b'0'));
                if text.starts_with('-') {
                    n.checked_mul(10)?.checked_sub(digit)
                } else {
                    n.checked_mul(10)?.checked_add(digit)
                }
            })?;
        let places = i32::try_from(fraction.len()).ok()?.checked_sub(exponent)?;
        let coefficient = if places < 0 {
            digits.checked_mul(10_i128.checked_pow(places.unsigned_abs())?)?
        } else {
            digits
        };
        let integer_width = if exponent > 0 {
            whole.len().checked_add(usize::try_from(exponent).ok()?)?
        } else {
            whole
                .len()
                .saturating_sub(usize::try_from(exponent.unsigned_abs()).ok()?)
        };
        Some(Self {
            coefficient,
            precision: u32::try_from(places.max(0)).ok()?,
            integer_width: integer_width
                .max(1)
                .saturating_add(usize::from(text.starts_with('-'))),
            negative_zero: coefficient == 0 && text.starts_with('-'),
        })
    }

    fn scaled(&self, precision: u32) -> Option<i128> {
        self.coefficient
            .checked_mul(10_i128.checked_pow(precision.checked_sub(self.precision)?)?)
    }
}

struct Sequence {
    first: i128,
    step: i128,
    last: i128,
    divisor: i128,
    unit: u128,
    precision: usize,
    integer_width: usize,
    negative_zero: bool,
}

impl Sequence {
    fn parse(args: &Args) -> Result<Self, &'static str> {
        let (first, step, last) = match args.numbers.as_slice() {
            [last] => ("1", "1", last),
            [first, last] => (first.as_str(), "1", last),
            [first, step, last] => (first.as_str(), step.as_str(), last),
            _ => return Err("expected one to three decimal operands"),
        };
        let decimal = |text| Decimal::parse(text).ok_or("expected a signed fixed-point number");
        let (first, step, last) = (decimal(first)?, decimal(step)?, decimal(last)?);
        if step.coefficient == 0 {
            return Err("increment must be nonzero");
        }
        let display = first.precision.max(step.precision);
        let scale = display.max(last.precision);
        let range = "number exceeds fixed-point range";
        Ok(Self {
            first: first.scaled(scale).ok_or(range)?,
            step: step.scaled(scale).ok_or(range)?,
            last: last.scaled(scale).ok_or(range)?,
            divisor: 10_i128
                .checked_pow(scale.saturating_sub(display))
                .ok_or(range)?,
            unit: 10_u128.checked_pow(display).ok_or(range)?,
            precision: usize::try_from(display).map_err(|_| range)?,
            negative_zero: first.negative_zero,
            integer_width: if args.equal_width {
                first.integer_width.max(last.integer_width)
            } else {
                0
            },
        })
    }

    fn number(&self, current: i128, out: &mut impl Write) -> io::Result<()> {
        let scaled = current.checked_div(self.divisor).unwrap_or_default();
        if self.precision == 0 && self.integer_width == 0 && !self.negative_zero {
            return out.write_all(itoa::Buffer::new().format(scaled).as_bytes());
        }
        let negative = scaled.is_negative() || (current == self.first && self.negative_zero);
        if negative {
            out.write_all(b"-")?;
        }
        let width = self.integer_width.saturating_sub(usize::from(negative));
        let magnitude = scaled.unsigned_abs();
        let integer = magnitude.checked_div(self.unit).unwrap_or_default();
        write!(out, "{integer:0width$}")?;
        if self.precision > 0 {
            let fraction = magnitude.checked_rem(self.unit).unwrap_or_default();
            write!(out, ".{fraction:0precision$}", precision = self.precision)?;
        }
        Ok(())
    }

    fn write(&self, sep: &[u8], out: &mut impl Write) -> io::Result<()> {
        let mut current = self.first;
        while if self.step > 0 {
            current <= self.last
        } else {
            current >= self.last
        } {
            if current != self.first {
                out.write_all(sep)?;
            }
            self.number(current, out)?;
            let Some(next) = current.checked_add(self.step) else {
                break;
            };
            current = next;
        }
        if (self.step > 0 && self.first <= self.last) || (self.step < 0 && self.first >= self.last)
        {
            out.write_all(b"\n")?;
        }
        out.flush()
    }
}

fn main() -> ExitCode {
    Args::run(|| {
        let args = Args::parse();
        let sequence = match Sequence::parse(&args) {
            Ok(sequence) => sequence,
            Err(error) => {
                eprintln!("seq: {error}");
                return ExitCode::FAILURE;
            }
        };
        let mut out = io::BufWriter::new(io::stdout().lock());
        match sequence.write(args.separator.as_encoded_bytes(), &mut out) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) if err.kind() == io::ErrorKind::BrokenPipe => ExitCode::from(141),
            Err(err) => {
                eprintln!("seq: {err}");
                ExitCode::FAILURE
            }
        }
    })
}
