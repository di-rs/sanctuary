use num_bigint::BigInt;
use num_traits::{Signed, ToPrimitive, Zero};
use std::{fmt, str::FromStr};

const LIMIT: u32 = 10_000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Number {
    units: BigInt,
    scale: u32,
}

fn ten(n: u32) -> BigInt {
    BigInt::from(10).pow(n)
}

impl From<u32> for Number {
    fn from(n: u32) -> Self {
        Self {
            units: BigInt::from(n),
            scale: 0,
        }
    }
}

impl FromStr for Number {
    type Err = &'static str;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (int, frac) = s.split_once('.').unwrap_or((s, ""));
        let scale = u32::try_from(frac.len()).map_err(|_| "scale out of range")?;
        if scale > LIMIT {
            return Err("scale out of range");
        }
        let (sign, int) = int
            .strip_prefix('_')
            .or_else(|| int.strip_prefix('-'))
            .map_or(("", int), |v| ("-", v));
        if int.is_empty() && frac.is_empty() {
            return Err("expected a number");
        }
        let digits = format!("{sign}{int}{frac}");
        let units = digits.parse().map_err(|_| "invalid decimal")?;
        Ok(Self { units, scale })
    }
}

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.units.is_zero() {
            return f.write_str("0");
        }
        let digits = self.units.abs().to_str_radix(10);
        if self.units.is_negative() {
            f.write_str("-")?;
        }
        let scale = usize::try_from(self.scale).map_err(|_| fmt::Error)?;
        if scale == 0 {
            return f.write_str(&digits);
        }
        if let Some(index) = digits.len().checked_sub(scale) {
            let (whole, part) = digits.split_at(index);
            write!(f, "{whole}.{part}")
        } else {
            let n = scale.saturating_sub(digits.len());
            write!(f, ".{:0<width$}{digits}", "", width = n)
        }
    }
}

impl Number {
    #[must_use]
    pub const fn scale(&self) -> u32 {
        self.scale
    }

    #[must_use]
    pub fn digits(&self) -> u32 {
        if self.units.is_zero() {
            self.scale.max(1)
        } else {
            u32::try_from(self.units.abs().to_str_radix(10).len()).unwrap_or(u32::MAX)
        }
    }

    /// # Errors
    /// Reports a negative or out-of-range unsigned calculator setting.
    pub fn setting(&self) -> Result<u32, &'static str> {
        self.adjusted(0)
            .to_u32()
            .filter(|n| *n <= LIMIT)
            .ok_or("setting outside supported range")
    }

    #[expect(
        clippy::arithmetic_side_effects,
        reason = "arbitrary-precision integers and nonzero powers of ten"
    )]
    fn adjusted(&self, scale: u32) -> BigInt {
        if scale >= self.scale {
            &self.units * ten(scale.saturating_sub(self.scale))
        } else {
            &self.units / ten(self.scale.saturating_sub(scale))
        }
    }

    /// # Errors
    /// Reports division by zero, an unsupported operator or an out-of-range exponent.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "arbitrary-precision integer operations with checked divisors"
    )]
    pub fn apply(&self, op: char, rhs: &Self, precision: u32) -> Result<Self, &'static str> {
        let scale = self.scale.max(rhs.scale);
        let (units, scale) = match op {
            '+' | '-' => {
                let a = self.adjusted(scale);
                let b = rhs.adjusted(scale);
                (if op == '+' { a + b } else { a - b }, scale)
            }
            '*' => {
                let full = self.scale.saturating_add(rhs.scale);
                let keep = full.min(precision.max(scale));
                (
                    &self.units * &rhs.units / ten(full.saturating_sub(keep)),
                    keep,
                )
            }
            '/' | '%' => {
                if rhs.units.is_zero() {
                    return Err("division by zero");
                }
                let power = rhs.scale.saturating_add(precision);
                let q = if power >= self.scale {
                    &self.units * ten(power.saturating_sub(self.scale)) / &rhs.units
                } else {
                    &self.units / (&rhs.units * ten(self.scale.saturating_sub(power)))
                };
                if op == '/' {
                    (q, precision)
                } else {
                    let keep = self.scale.max(power);
                    (
                        self.adjusted(keep) - q * &rhs.units * ten(keep.saturating_sub(power)),
                        keep,
                    )
                }
            }
            '^' => {
                let n = rhs.adjusted(0);
                let exp = n
                    .abs()
                    .to_u32()
                    .filter(|v| *v <= LIMIT)
                    .ok_or("exponent out of range")?;
                if exp == 0 {
                    return Ok(Self::from(1));
                }
                let full = self
                    .scale
                    .checked_mul(exp)
                    .filter(|n| *n <= LIMIT)
                    .ok_or("power scale out of range")?;
                let value = Self {
                    units: self.units.pow(exp),
                    scale: full,
                };
                if n.is_negative() {
                    return Self::from(1).apply('/', &value, precision);
                }
                let keep = full.min(self.scale.max(precision));
                (value.adjusted(keep), keep)
            }
            _ => return Err("unsupported arithmetic operator"),
        };
        Ok(Self { units, scale })
    }
}
