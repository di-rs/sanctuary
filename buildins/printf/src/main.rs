use clap::Parser;
use cli_schema::Schema;
use std::{
    ffi::{OsStr, OsString},
    io::{self, Write},
    process::ExitCode,
    sync::LazyLock,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        allow_hyphen_values = true,
        value_name = "FORMAT",
        help = "Output format with directives and backslash escapes"
    )]
    format: OsString,
    #[arg(
        trailing_var_arg = true,
        allow_hyphen_values = true,
        value_name = "ARGUMENT",
        help = "Values consumed by the format, repeated as needed"
    )]
    values: Vec<OsString>,
}

fn locale_codeset() -> String {
    let locale = ["LC_ALL", "LC_CTYPE", "LANG"]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty());
    let name = locale.as_deref().unwrap_or("C");
    if matches!(name, "C" | "POSIX") {
        return "ASCII".into();
    }
    // musl uses UTF-8 for all named locales other than C and POSIX.
    if cfg!(target_env = "musl")
        || name.eq_ignore_ascii_case("C.UTF-8")
        || name.eq_ignore_ascii_case("C.UTF8")
    {
        return "UTF-8".into();
    }
    installed_codeset(name).unwrap_or_else(|| "ASCII".into())
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn installed_codeset(name: &str) -> Option<String> {
    let locale = locale::SystemLocaleFactory::new(name).ok()?;
    Some(
        locale
            .langinfo(locale::linux::langinfo::CODESET)
            .into_owned(),
    )
}

#[cfg(target_os = "macos")]
fn installed_codeset(name: &str) -> Option<String> {
    // Darwin locale aliases point to the character table for the actual codeset.
    let entry = std::path::Path::new(name);
    if entry.file_name()? != name {
        return None;
    }
    let table = std::path::Path::new("/usr/share/locale")
        .join(entry)
        .join("LC_CTYPE")
        .canonicalize()
        .ok()?;
    let owner = table.parent()?.file_name()?.to_str()?;
    Some(
        owner
            .split_once('.')
            .map_or(owner, |(_, encoding)| encoding)
            .to_owned(),
    )
}

#[cfg(not(any(target_os = "macos", all(target_os = "linux", target_env = "gnu"))))]
fn installed_codeset(name: &str) -> Option<String> {
    let base = name.split('@').next()?;
    base.split_once('.')
        .map(|(_, encoding)| encoding.to_owned())
}

static CODESET: LazyLock<String> = LazyLock::new(locale_codeset);

fn write_unicode(out: &mut Vec<u8>, number: u32, escape: u8) -> io::Result<()> {
    let Some(ch) = char::from_u32(number) else {
        if number > u32::from(char::MAX) {
            return write!(out, "\\U{number:08X}");
        }
        let name = match escape {
            b'u' => format!("\\u{number:04x}"),
            _ => format!("\\U{number:08x}"),
        };
        return Err(io::Error::other(format!(
            "invalid universal character name {name}"
        )));
    };
    let mut buffer = [0; 4];
    let utf8: &str = ch.encode_utf8(&mut buffer);
    if ch.is_ascii()
        || CODESET.eq_ignore_ascii_case("UTF-8")
        || CODESET.eq_ignore_ascii_case("UTF8")
    {
        out.extend_from_slice(utf8.as_bytes());
        return Ok(());
    }
    #[cfg(not(target_env = "musl"))]
    if let Ok(encoded) = iconv_native::convert(utf8.as_bytes(), "UTF-8", &CODESET)
        && !matches!(encoded.as_slice(), b"?" | b"*")
    {
        out.extend_from_slice(&encoded);
        return Ok(());
    }
    if u16::try_from(number).is_ok() {
        write!(out, "\\u{number:04X}")?;
    } else {
        write!(out, "\\U{number:08X}")?;
    }
    Ok(())
}

fn escaped<'a>(
    mut bytes: &'a [u8],
    argument: bool,
    out: &mut Vec<u8>,
) -> io::Result<(bool, &'a [u8])> {
    while let Some((&byte, tail)) = bytes.split_first() {
        if byte == b'%' && !argument {
            break;
        }
        bytes = tail;
        if byte != b'\\' {
            out.push(byte);
            continue;
        }
        let Some((&value, tail)) = bytes.split_first() else {
            out.push(byte);
            break;
        };
        bytes = tail;
        let direct = match value {
            b'a' => 7,
            b'b' => 8,
            b'e' | b'E' => 27,
            b'f' => 12,
            b'n' => 10,
            b'r' => 13,
            b't' => 9,
            b'v' => 11,
            b'\\' => b'\\',
            b'"' => b'"',
            b'c' => return Ok((true, bytes)),
            _ => {
                let (base, limit, mut number, optional_digits) = match value {
                    b'0' if argument => (8, 3, 0, true),
                    b'0'..=b'7' if !argument => (8, 2, u32::from(value.saturating_sub(b'0')), true),
                    b'x' => (16, 2, 0, false),
                    b'u' => (16, 4, 0, false),
                    b'U' => (16, 8, 0, false),
                    _ => {
                        out.extend_from_slice(&[b'\\', value]);
                        continue;
                    }
                };
                let start = bytes.len();
                for _ in 0..limit {
                    let Some((&digit, rest)) = bytes.split_first() else {
                        break;
                    };
                    let Some(part) = char::from(digit).to_digit(base) else {
                        break;
                    };
                    number = number
                        .checked_mul(base)
                        .and_then(|n| n.checked_add(part))
                        .ok_or_else(|| io::Error::other("escape overflow"))?;
                    bytes = rest;
                }
                let count = start.saturating_sub(bytes.len());
                if (!optional_digits && count == 0)
                    || (matches!(value, b'u' | b'U') && count != limit)
                {
                    return Err(io::Error::other("missing hexadecimal number in escape"));
                }
                if matches!(value, b'u' | b'U') {
                    write_unicode(out, number, value)?;
                    continue;
                }
                number.to_le_bytes().first().copied().unwrap_or_default()
            }
        };
        out.push(direct);
    }
    Ok((false, bytes))
}

fn quoted_character(data: &[u8]) -> Option<(u32, &[u8])> {
    let (&first, rest) = data.split_first()?;
    if !first.is_ascii()
        && (CODESET.eq_ignore_ascii_case("UTF-8") || CODESET.eq_ignore_ascii_case("UTF8"))
        && let Some(ch) = data.utf8_chunks().next()?.valid().chars().next()
    {
        return Some((u32::from(ch), data.split_at(ch.len_utf8()).1));
    }
    Some((u32::from(first), rest))
}

fn integer(value: &[u8], signed: bool, status: &mut ExitCode) -> (bool, u64) {
    if let Some(tail) = value
        .strip_prefix(b"'")
        .or_else(|| value.strip_prefix(b"\""))
        && let Some((ch, rest)) = quoted_character(tail)
    {
        if !rest.is_empty() && std::env::var_os("POSIXLY_CORRECT").is_none() {
            let mut err = io::stderr().lock();
            let _ = err.write_all(b"printf: warning: ");
            let _ = err.write_all(rest);
            let _ = writeln!(
                err,
                ": character(s) following character constant have been ignored"
            );
        }
        return (false, u64::from(ch));
    }
    if value.is_empty() {
        return (false, 0);
    }
    let text = value.trim_ascii_start();
    let negative = text.starts_with(b"-");
    let unsigned = text
        .strip_prefix(b"-")
        .or_else(|| text.strip_prefix(b"+"))
        .unwrap_or(text);
    let hex = unsigned
        .strip_prefix(b"0x")
        .or_else(|| unsigned.strip_prefix(b"0X"))
        .filter(|tail| tail.first().is_some_and(u8::is_ascii_hexdigit));
    let (digits, radix) = match hex {
        Some(hex) => (hex, 16),
        None if unsigned.starts_with(b"0") => (unsigned, 8),
        None => (unsigned, 10),
    };
    let length = digits
        .iter()
        .take_while(|&&d| char::from(d).is_digit(radix))
        .count();
    let (prefix, rest) = digits.split_at(length);
    let limit = match (signed, negative) {
        (false, _) => u64::MAX,
        (true, true) => i64::MIN.unsigned_abs(),
        (true, false) => i64::MAX.unsigned_abs(),
    };
    let magnitude = std::str::from_utf8(prefix)
        .ok()
        .and_then(|s| u64::from_str_radix(s, radix).ok());
    let (result, diagnostic) = match magnitude {
        _ if prefix.is_empty() => ((false, 0), "expected a numeric value"),
        Some(n) if n <= limit && rest.is_empty() => return (negative, n),
        Some(n) if n <= limit => ((negative, n), "value not completely converted"),
        _ => ((signed && negative, limit), "numerical result out of range"),
    };
    eprintln!("printf: '{}': {diagnostic}", String::from_utf8_lossy(value));
    *status = ExitCode::FAILURE;
    result
}

fn pad(out: &mut impl Write, byte: u8, mut count: usize) -> io::Result<()> {
    let buf = [byte; 128];
    while count > 0 {
        let n = count.min(buf.len());
        let (part, _) = buf.split_at(n);
        out.write_all(part)?;
        count = count.saturating_sub(n);
    }
    Ok(())
}

#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each flag corresponds to an independent printf format modifier"
)]
struct Spec {
    left: bool,
    plus: bool,
    space: bool,
    alt: bool,
    zero: bool,
    width: usize,
    precision: Option<usize>,
}

fn digits(source: &[u8]) -> io::Result<(usize, &[u8])> {
    let length = source.iter().take_while(|c| c.is_ascii_digit()).count();
    let (number, rest) = source.split_at(length);
    let n = if number.is_empty() {
        0
    } else {
        std::str::from_utf8(number)
            .map_err(io::Error::other)?
            .parse()
            .map_err(io::Error::other)?
    };
    Ok((n, rest))
}

impl Spec {
    fn parse(mut source: &[u8]) -> io::Result<(Self, u8, &[u8])> {
        let mut spec = Self::default();
        while let Some((&flag, rest)) = source.split_first() {
            match flag {
                b'-' => spec.left = true,
                b'+' => spec.plus = true,
                b' ' => spec.space = true,
                b'#' => spec.alt = true,
                b'0' => spec.zero = true,
                _ => break,
            }
            source = rest;
        }
        (spec.width, source) = digits(source)?;
        if let Some(rest) = source.strip_prefix(b".") {
            let (n, tail) = digits(rest)?;
            spec.precision = Some(n);
            source = tail;
        }
        let (&directive, rest) = source
            .split_first()
            .ok_or_else(|| io::Error::other("missing format directive"))?;
        Ok((spec, directive, rest))
    }

    fn field(
        &self,
        out: &mut impl Write,
        prefix: &[u8],
        body: &[u8],
        zeros: usize,
        numeric: bool,
    ) -> io::Result<()> {
        let spare = self.width.saturating_sub(
            prefix
                .len()
                .saturating_add(body.len())
                .saturating_add(zeros),
        );
        let zero = self.zero && !self.left && self.precision.is_none() && numeric;
        if !self.left && !zero {
            pad(out, b' ', spare)?;
        }
        out.write_all(prefix)?;
        pad(
            out,
            b'0',
            zeros.saturating_add(if zero { spare } else { 0 }),
        )?;
        out.write_all(body)?;
        if self.left {
            pad(out, b' ', spare)?;
        }
        Ok(())
    }

    fn emit(
        &self,
        kind: u8,
        data: &[u8],
        out: &mut impl Write,
        status: &mut ExitCode,
    ) -> io::Result<bool> {
        match kind {
            b's' | b'c' | b'b' => {
                let mut buffer = Vec::new();
                let cancel = kind == b'b'
                    && match escaped(data, true, &mut buffer) {
                        Ok((stop, _)) => stop,
                        Err(error) => {
                            out.write_all(&buffer)?;
                            return Err(error);
                        }
                    };
                let body = if kind == b'b' {
                    buffer.as_slice()
                } else {
                    data
                };
                let n = if kind == b'c' {
                    1.min(body.len())
                } else {
                    self.precision.unwrap_or(body.len()).min(body.len())
                };
                let (body, _) = body.split_at(n);
                self.field(
                    out,
                    b"",
                    if kind == b'c' && body.is_empty() {
                        b"\0"
                    } else {
                        body
                    },
                    0,
                    false,
                )?;
                Ok(cancel)
            }
            b'd' | b'i' | b'u' | b'o' | b'x' | b'X' => {
                let signed = matches!(kind, b'd' | b'i');
                let (negative, magnitude) = integer(data, signed, status);
                let value = if negative && !signed {
                    magnitude.wrapping_neg()
                } else {
                    magnitude
                };
                let formatted = if self.precision == Some(0) && value == 0 {
                    String::new()
                } else {
                    match kind {
                        b'o' => format!("{value:o}"),
                        b'x' => format!("{value:x}"),
                        b'X' => format!("{value:X}"),
                        _ => value.to_string(),
                    }
                };
                let zeros = self.precision.unwrap_or(0).saturating_sub(formatted.len());
                let prefix: &[u8] = match kind {
                    b'd' | b'i' if negative && value != 0 => b"-",
                    b'd' | b'i' if self.plus => b"+",
                    b'd' | b'i' if self.space => b" ",
                    b'o' if self.alt && zeros == 0 && !formatted.starts_with('0') => b"0",
                    b'x' if self.alt && value != 0 => b"0x",
                    b'X' if self.alt && value != 0 => b"0X",
                    _ => b"",
                };
                self.field(out, prefix, formatted.as_bytes(), zeros, true)?;
                Ok(false)
            }
            _ => Err(io::Error::other("unsupported conversion directive")),
        }
    }
}

fn format(args: &Args, out: &mut impl Write) -> io::Result<ExitCode> {
    let mut status = ExitCode::SUCCESS;
    let mut values = args.values.iter().peekable();
    loop {
        let mut used = false;
        let mut text = args.format.as_encoded_bytes();
        while !text.is_empty() {
            let mut bytes = Vec::new();
            let parsed = escaped(text, false, &mut bytes);
            out.write_all(&bytes)?;
            let (stop, rest) = parsed?;
            if stop {
                return Ok(status);
            }
            let Some(tail) = rest.strip_prefix(b"%") else {
                break;
            };
            if let Some(remaining) = tail.strip_prefix(b"%") {
                out.write_all(b"%")?;
                text = remaining;
                continue;
            }
            let (spec, directive, remaining) = Spec::parse(tail)?;
            let value = values.next().map_or(&[][..], |s| s.as_encoded_bytes());
            if spec.emit(directive, value, out, &mut status)? {
                return Ok(status);
            }
            used = true;
            text = remaining;
        }
        if !used || values.peek().is_none() {
            return Ok(status);
        }
    }
}

fn parse_args() -> Args {
    let mut argv = std::env::args_os();
    let program = argv.next();
    let mut operands = argv.collect::<Vec<_>>();
    let sole_option = matches!(operands.as_slice(), [value] if matches!(value.to_str(), Some("-h" | "--help" | "-V" | "--version")));
    if !sole_option
        && operands
            .first()
            .is_some_and(|value| value != OsStr::new("--"))
    {
        operands.insert(0, "--".into());
    }
    Args::parse_from(program.into_iter().chain(operands))
}

fn main() -> ExitCode {
    Args::run(|| {
        let mut out = io::BufWriter::new(io::stdout().lock());
        let status = format(&parse_args(), &mut out);
        out.flush().and(status).unwrap_or_else(|error| {
            eprintln!("printf: {error}");
            ExitCode::FAILURE
        })
    })
}
