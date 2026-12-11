use std::{
    ffi::{OsStr, OsString},
    io,
    os::unix::ffi::OsStrExt,
    path::PathBuf,
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Status {
    None,
    Records,
    #[default]
    Transfer,
}

#[derive(Default)]
pub struct Conversion {
    pub keep: bool,
    pub pad: bool,
}

pub struct Options {
    pub input: Option<PathBuf>,
    pub output: Option<PathBuf>,
    pub input_block: usize,
    pub output_block: usize,
    pub direct_blocks: bool,
    pub skip: u64,
    pub seek: u64,
    pub count: u64,
    pub conversion: Conversion,
    pub full: bool,
    pub status: Status,
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}

fn number(raw: &OsStr) -> io::Result<u64> {
    let text = raw.to_str().ok_or_else(|| invalid("invalid number"))?;
    let mut product = 1_u64;
    for factor in text.split('x') {
        let end = factor.bytes().take_while(u8::is_ascii_digit).count();
        let (digits, suffix) = factor.split_at(end);
        let value = digits
            .parse::<u64>()
            .map_err(|_| invalid(format!("invalid number: {text}")))?;
        let unit: u64 = match suffix {
            "" | "c" => 1,
            "w" => 2,
            "b" => 512,
            _ => {
                let mut chars = suffix.chars();
                let exponent = chars
                    .next()
                    .and_then(|c| "KMGTPEZYRQ".find(c.to_ascii_uppercase()))
                    .and_then(|n| u32::try_from(n.saturating_add(1)).ok())
                    .ok_or_else(|| invalid("unknown multiplier"))?;
                let base: u64 = match chars.as_str() {
                    "" | "iB" => 1024,
                    "B" => 1000,
                    _ => return Err(invalid("unknown multiplier")),
                };
                base.checked_pow(exponent)
                    .ok_or_else(|| invalid("multiplier too large"))?
            }
        };
        product = product
            .checked_mul(value)
            .and_then(|n| n.checked_mul(unit))
            .ok_or_else(|| invalid("number too large"))?;
    }
    Ok(product)
}

fn block(value: &OsStr) -> io::Result<usize> {
    let n = usize::try_from(number(value)?).map_err(io::Error::other)?;
    if n == 0 {
        Err(invalid("zero block size"))
    } else {
        Ok(n)
    }
}

impl Options {
    pub fn parse(operands: &[OsString]) -> io::Result<Self> {
        let mut options = Self {
            input: None,
            output: None,
            input_block: 512,
            output_block: 512,
            direct_blocks: false,
            skip: 0,
            seek: 0,
            count: u64::MAX,
            conversion: Conversion::default(),
            full: false,
            status: Status::Transfer,
        };
        let mut both = None;
        for operand in operands {
            let mut parts = operand.as_bytes().splitn(2, |b| *b == b'=');
            let name = parts.next().unwrap_or_default();
            let value =
                OsStr::from_bytes(parts.next().ok_or_else(|| invalid("expected NAME=VALUE"))?);
            match name {
                b"if" => options.input = Some(value.into()),
                b"of" => options.output = Some(value.into()),
                b"bs" => both = Some(block(value)?),
                b"ibs" => options.input_block = block(value)?,
                b"obs" => options.output_block = block(value)?,
                b"count" => options.count = number(value)?,
                b"skip" | b"iseek" => options.skip = number(value)?,
                b"seek" | b"oseek" => options.seek = number(value)?,
                b"iflag" if value == "fullblock" => options.full = true,
                b"conv" => {
                    for item in value.as_bytes().split(|b| *b == b',') {
                        match item {
                            b"notrunc" => options.conversion.keep = true,
                            b"sync" => options.conversion.pad = true,
                            _ => return Err(invalid("unsupported conversion")),
                        }
                    }
                }
                b"status" => {
                    options.status = match value.as_bytes() {
                        b"none" => Status::None,
                        b"noxfer" => Status::Records,
                        _ => return Err(invalid("unsupported status")),
                    }
                }
                _ => {
                    return Err(invalid(format!(
                        "unsupported operand: {}",
                        operand.to_string_lossy()
                    )));
                }
            }
        }
        if let Some(size) = both {
            options.input_block = size;
            options.output_block = size;
            options.direct_blocks = true;
        }
        Ok(options)
    }
}
