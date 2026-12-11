use serde::{Serialize, Serializer, ser::Error};
use serde_json::value::RawValue;
use std::fmt::{self, Write};

// jq 1.8.2's decNumber context bounds the adjusted exponent and the subnormal quantum.
const MAX_ADJUSTED: i64 = 999_999_999;
const MIN_QUANTUM: i64 = -1_147_483_646;

#[derive(Clone)]
pub struct Number {
    negative: bool,
    digits: String,
    power: i64,
}

fn length(text: &str) -> i64 {
    i64::try_from(text.len()).unwrap_or(i64::MAX)
}

impl Number {
    pub fn from_literal(literal: &str) -> Option<Self> {
        let negative = literal.starts_with('-');
        let unsigned = literal.strip_prefix(['+', '-']).unwrap_or(literal);
        let (mantissa, exponent) = unsigned.split_once(['e', 'E']).unwrap_or((unsigned, "0"));
        let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let exponent_digits = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
        if whole.is_empty() && fraction.is_empty()
            || exponent_digits.is_empty()
            || !whole
                .bytes()
                .chain(fraction.bytes())
                .chain(exponent_digits.bytes())
                .all(|b| b.is_ascii_digit())
        {
            return None;
        }
        let power = exponent
            .parse::<i64>()
            .unwrap_or_else(|_| {
                if exponent.starts_with('-') {
                    i64::MIN
                } else {
                    i64::MAX
                }
            })
            .saturating_sub(length(fraction));
        let mut digits = String::with_capacity(mantissa.len());
        digits.extend(
            whole
                .chars()
                .chain(fraction.chars())
                .skip_while(|c| *c == '0'),
        );
        if digits.is_empty() {
            digits.push('0');
        }
        let mut result = Self {
            negative,
            digits,
            power,
        };
        if result.power < MIN_QUANTUM {
            result.round_subnormal();
        }
        if result.digits == "0" {
            result.power = result.power.min(MAX_ADJUSTED);
        }
        Some(result)
    }

    fn adjusted(&self) -> i64 {
        self.power
            .saturating_add(length(&self.digits).saturating_sub(1))
    }

    fn overflowed(&self) -> bool {
        self.adjusted() > MAX_ADJUSTED
    }

    fn round_subnormal(&mut self) {
        let remove = MIN_QUANTUM.saturating_sub(self.power);
        let keep = length(&self.digits).saturating_sub(remove);
        let round_up = usize::try_from(keep)
            .ok()
            .and_then(|i| self.digits.as_bytes().get(i))
            .is_some_and(|b| *b >= b'5');
        self.digits
            .truncate(usize::try_from(keep).unwrap_or_default());
        if round_up {
            let prefix = self.digits.trim_end_matches('9').len();
            let nines = self.digits.len().saturating_sub(prefix);
            self.digits.truncate(prefix);
            if let Some(last) = self.digits.pop() {
                self.digits
                    .push(char::from_u32(u32::from(last).saturating_add(1)).unwrap_or('0'));
            } else {
                self.digits.push('1');
            }
            self.digits.extend(std::iter::repeat_n('0', nines));
        } else if self.digits.is_empty() {
            self.digits.push('0');
        }
        self.power = MIN_QUANTUM;
    }

    pub const fn absolute(mut self) -> Self {
        self.negative = false;
        self
    }
}

impl From<usize> for Number {
    fn from(value: usize) -> Self {
        Self {
            negative: false,
            digits: value.to_string(),
            power: 0,
        }
    }
}

impl PartialEq for Number {
    fn eq(&self, other: &Self) -> bool {
        if self.digits == "0" && other.digits == "0" {
            return true;
        }
        self.negative == other.negative
            && if self.overflowed() || other.overflowed() {
                self.overflowed() && other.overflowed()
            } else {
                self.adjusted() == other.adjusted()
                    && self.digits.trim_end_matches('0') == other.digits.trim_end_matches('0')
            }
    }
}

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.negative {
            f.write_str("-")?;
        }
        if self.overflowed() {
            return f.write_str("1.7976931348623157e+308");
        }
        let adjusted = self.adjusted();
        if self.power > 0 || adjusted < -6 {
            let (first, rest) = self.digits.split_at(1);
            f.write_str(first)?;
            if !rest.is_empty() {
                write!(f, ".{rest}")?;
            }
            write!(f, "E{adjusted:+}")
        } else if self.power == 0 {
            f.write_str(&self.digits)
        } else if adjusted < 0 {
            f.write_str("0.")?;
            for _ in adjusted.saturating_add(1)..0 {
                f.write_char('0')?;
            }
            f.write_str(&self.digits)
        } else {
            let point = usize::try_from(adjusted.saturating_add(1)).map_err(|_| fmt::Error)?;
            let (whole, fraction) = self.digits.split_at_checked(point).ok_or(fmt::Error)?;
            write!(f, "{whole}.{fraction}")
        }
    }
}

impl Serialize for Number {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        RawValue::from_string(self.to_string())
            .map_err(S::Error::custom)?
            .serialize(serializer)
    }
}
