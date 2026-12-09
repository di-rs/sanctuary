use clap::Parser;
use cli_schema::Schema;
use std::{
    ffi::OsString,
    io::{self, BufRead, Write},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each switch independently modifies a translation"
)]
struct Args {
    #[arg(
        short = 'c',
        short_alias = 'C',
        long,
        help = "Use bytes absent from SET1"
    )]
    complement: bool,
    #[arg(short, long, help = "Delete bytes in SET1")]
    delete: bool,
    #[arg(short, long, help = "Collapse repeated output bytes in the last set")]
    squeeze_repeats: bool,
    #[arg(
        short,
        long,
        help = "Truncate SET1 to the size of SET2 for translation"
    )]
    truncate_set1: bool,
    #[arg(
        value_name = "SET1",
        help = "Source byte set, ranges, escapes, and character classes"
    )]
    first: OsString,
    #[arg(value_name = "SET2", help = "Destination byte set")]
    second: Option<OsString>,
}

fn class(name: &[u8], byte: u8) -> io::Result<bool> {
    Ok(match name {
        b"alnum" => byte.is_ascii_alphanumeric(),
        b"alpha" => byte.is_ascii_alphabetic(),
        b"blank" => matches!(byte, b' ' | b'\t'),
        b"cntrl" => byte.is_ascii_control(),
        b"digit" => byte.is_ascii_digit(),
        b"graph" => byte.is_ascii_graphic(),
        b"lower" => byte.is_ascii_lowercase(),
        b"print" => byte.is_ascii_graphic() || byte == b' ',
        b"punct" => byte.is_ascii_punctuation(),
        b"space" => byte.is_ascii_whitespace() || byte == 11,
        b"upper" => byte.is_ascii_uppercase(),
        b"xdigit" => byte.is_ascii_hexdigit(),
        _ => return Err(io::Error::other("unknown character class")),
    })
}

fn atom(source: &[u8]) -> io::Result<(u8, &[u8])> {
    let (&first, rest) = source
        .split_first()
        .ok_or_else(|| io::Error::other("missing byte"))?;
    if first != b'\\' {
        return Ok((first, rest));
    }
    let Some((&escape, rest)) = rest.split_first() else {
        return Ok((b'\\', rest));
    };
    let byte = match escape {
        b'0'..=b'7' => {
            let mut value = escape.saturating_sub(b'0');
            let mut remaining = rest;
            for _ in 0..2 {
                let Some((&next, tail)) = remaining.split_first() else {
                    break;
                };
                if !(b'0'..=b'7').contains(&next) {
                    break;
                }
                let Some(new) = value
                    .checked_mul(8)
                    .and_then(|n| n.checked_add(next.saturating_sub(b'0')))
                else {
                    break;
                };
                value = new;
                remaining = tail;
            }
            return Ok((value, remaining));
        }
        b'a' => 7,
        b'b' => 8,
        b'f' => 12,
        b'n' => b'\n',
        b'r' => b'\r',
        b't' => b'\t',
        b'v' => 11,
        byte => byte,
    };
    Ok((byte, rest))
}

fn set(mut source: &[u8]) -> io::Result<Vec<u8>> {
    let mut result = Vec::new();
    while !source.is_empty() {
        if let Some(tail) = source.strip_prefix(b"[:") {
            let end = tail
                .windows(2)
                .position(|w| w == b":]")
                .ok_or_else(|| io::Error::other("unterminated character class"))?;
            let (name, rest) = tail.split_at(end);
            for byte in u8::MIN..=u8::MAX {
                if class(name, byte)? {
                    result.push(byte);
                }
            }
            source = rest.strip_prefix(b":]").unwrap_or(rest);
            continue;
        }
        let (start, rest) = atom(source)?;
        if let Some(after_dash) = rest.strip_prefix(b"-").filter(|rest| !rest.is_empty()) {
            let (end, tail) = atom(after_dash)?;
            if start > end {
                return Err(io::Error::other("reversed range"));
            }
            result.extend(start..=end);
            source = tail;
        } else {
            result.push(start);
            source = rest;
        }
    }
    Ok(result)
}

fn membership(set: &[u8]) -> [bool; 256] {
    let mut present = [false; 256];
    for &value in set {
        if let Some(slot) = present.get_mut(usize::from(value)) {
            *slot = true;
        }
    }
    present
}

impl Args {
    fn run_stream(&self) -> io::Result<()> {
        let mut first = set(self.first.as_encoded_bytes())?;
        if self.complement {
            let excluded = membership(&first);
            first = (u8::MIN..=u8::MAX)
                .filter(|v| excluded.get(usize::from(*v)) == Some(&false))
                .collect();
        }
        let second = self
            .second
            .as_ref()
            .map(|v| set(v.as_encoded_bytes()))
            .transpose()?;
        if (!self.delete && !self.squeeze_repeats && second.is_none())
            || (self.delete && self.squeeze_repeats != second.is_some())
        {
            return Err(io::Error::other(
                "incorrect number of sets for the chosen operation",
            ));
        }
        let squeeze = membership(second.as_deref().unwrap_or(&first));
        let mut table: [Option<u8>; 256] = std::array::from_fn(|i| u8::try_from(i).ok());
        if self.delete {
            for byte in first {
                if let Some(slot) = table.get_mut(usize::from(byte)) {
                    *slot = None;
                }
            }
        } else if let Some(to) = second {
            if !first.is_empty() && to.is_empty() && !self.truncate_set1 {
                return Err(io::Error::other("empty destination set"));
            }
            for (i, byte) in first.into_iter().enumerate() {
                let dest = to
                    .get(i)
                    .or_else(|| if self.truncate_set1 { None } else { to.last() });
                if let (Some(&mapped), Some(slot)) = (dest, table.get_mut(usize::from(byte))) {
                    *slot = Some(mapped);
                }
            }
        }
        let mut input = io::stdin().lock();
        let mut out = io::BufWriter::new(io::stdout().lock());
        let mut previous = None;
        let mut buffer = Vec::new();
        loop {
            let source = input.fill_buf()?;
            if source.is_empty() {
                break;
            }
            buffer.clear();
            for &old in source {
                if let Some(&Some(byte)) = table.get(usize::from(old)) {
                    if !self.squeeze_repeats
                        || previous != Some(byte)
                        || squeeze.get(usize::from(byte)) != Some(&true)
                    {
                        buffer.push(byte);
                    }
                    previous = Some(byte);
                }
            }
            let count = source.len();
            out.write_all(&buffer)?;
            input.consume(count);
        }
        drop(input);
        out.flush()
    }
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| Args::parse().run_stream().map(|()| ExitCode::SUCCESS))
}
