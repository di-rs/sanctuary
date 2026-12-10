use clap::Parser;
use cli_schema::Schema;
use std::{
    ffi::OsString,
    io::{self, BufRead, Write},
    num::{NonZeroU64, NonZeroU128},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about, disable_help_flag = true)]
struct Args {
    #[arg(long, action = clap::ArgAction::Help, help = "Print help")]
    help: Option<bool>,
    #[arg(short = 'h', long, help = "Show repeated factors with exponents")]
    exponents: bool,
    #[arg(value_name = "NUMBER", help = "Unsigned decimal integers")]
    numbers: Vec<OsString>,
}

fn reduce(value: u128, modulus: NonZeroU64) -> u64 {
    u64::try_from(value % NonZeroU128::from(modulus)).unwrap_or_default()
}

fn multiply(a: u64, b: u64, modulus: NonZeroU64) -> u64 {
    reduce(u128::from(a).wrapping_mul(u128::from(b)), modulus)
}

fn power(mut base: u64, mut exponent: u64, modulus: NonZeroU64) -> u64 {
    let mut result = 1;
    while exponent != 0 {
        if exponent & 1 == 1 {
            result = multiply(result, base, modulus);
        }
        exponent >>= 1;
        base = multiply(base, base, modulus);
    }
    result
}

fn prime(n: NonZeroU64) -> bool {
    let last = n.get().wrapping_sub(1);
    let twos = last.trailing_zeros();
    for base in [2, 325, 9_375, 28_178, 450_775, 9_780_504, 1_795_265_022] {
        if base % n == 0 {
            continue;
        }
        let mut value = power(base, last >> twos, n);
        if value == 1 || value == last {
            continue;
        }
        if !(1..twos).any(|_| {
            value = multiply(value, value, n);
            value == last
        }) {
            return false;
        }
    }
    true
}

fn gcd(mut first: u64, mut second: u64) -> u64 {
    while let Some(nonzero) = NonZeroU64::new(second) {
        (first, second) = (second, first % nonzero);
    }
    first
}

fn rho(n: NonZeroU64, constant: u128) -> Option<u64> {
    let advance = |x: u64| {
        reduce(
            u128::from(x)
                .wrapping_mul(u128::from(x))
                .wrapping_add(constant),
            n,
        )
    };
    let mut point = 2;
    for power in 0..18 {
        let span = 1_usize << power;
        let anchor = point;
        for _ in 0..span {
            point = advance(point);
        }
        for start in (0..span).step_by(64) {
            let length = span.saturating_sub(start).min(64);
            let mut saved = point;
            let mut product = 1;
            for _ in 0..length {
                point = advance(point);
                product = multiply(product, anchor.abs_diff(point), n);
            }
            let candidate = gcd(product, n.get());
            if candidate == n.get() {
                return (0..length).find_map(|_| {
                    saved = advance(saved);
                    let factor = gcd(anchor.abs_diff(saved), n.get());
                    (factor > 1 && factor < n.get()).then_some(factor)
                });
            }
            if candidate > 1 {
                return Some(candidate);
            }
        }
    }
    None
}

fn divisor(n: NonZeroU64) -> u64 {
    (1..=32)
        .find_map(|constant| rho(n, constant))
        .or_else(|| {
            (3..=n.get().isqrt())
                .step_by(2)
                .find(|&p| n.get().is_multiple_of(p))
        })
        .unwrap_or_else(|| n.get())
}

fn factors(mut n: u64) -> Vec<u64> {
    let mut result = Vec::new();
    for p in [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37] {
        while n > 1 && n.is_multiple_of(p) {
            result.push(p);
            n = n.checked_div(p).unwrap_or_default();
        }
    }
    let mut pending = vec![n];
    while let Some(part) = pending.pop() {
        if part < 2 {
            continue;
        }
        let Some(nonzero) = NonZeroU64::new(part) else {
            continue;
        };
        if prime(nonzero) {
            result.push(part);
        } else {
            let d = divisor(nonzero);
            pending.push(d);
            pending.push(part.checked_div(d).unwrap_or_default());
        }
    }
    result.sort_unstable();
    result
}

fn number(out: &mut impl Write, bytes: &[u8], exponents: bool) -> io::Result<bool> {
    let Some(n) = std::str::from_utf8(bytes)
        .ok()
        .and_then(|text| text.parse::<u64>().ok())
    else {
        eprintln!(
            "factor: invalid unsigned 64-bit integer: {}",
            String::from_utf8_lossy(bytes)
        );
        return Ok(false);
    };
    write!(out, "{n}:")?;
    for group in factors(n).chunk_by(|a, b| a == b) {
        if let Some(first) = group.first() {
            if exponents && group.len() > 1 {
                write!(out, " {first}^{}", group.len())?;
            } else {
                for item in group {
                    write!(out, " {item}")?;
                }
            }
        }
    }
    out.write_all(b"\n")?;
    Ok(true)
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let mut out = io::BufWriter::new(io::stdout().lock());
        let mut valid = true;
        if args.numbers.is_empty() {
            for line in io::stdin().lock().split(b'\n') {
                for token in line?
                    .split(u8::is_ascii_whitespace)
                    .filter(|t| !t.is_empty())
                {
                    valid &= number(&mut out, token, args.exponents)?;
                }
            }
        } else {
            for operand in args.numbers {
                valid &= number(&mut out, operand.as_encoded_bytes(), args.exponents)?;
            }
        }
        out.flush()?;
        Ok(if valid {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        })
    })
}
