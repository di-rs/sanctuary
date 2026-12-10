use data_encoding::{BASE32, BASE32HEX, BASE64, BASE64URL, HEXUPPER};
use num_bigint::BigUint;
use std::{
    fs::File,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

const Z85: &[u8] =
    b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ.-:+=^!/*?&<>()[]{}@%$#";
const BASE58: &[u8] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Base64,
    Base64Url,
    Base32,
    Base32Hex,
    Base16,
    Base2Msbf,
    Base2Lsbf,
    Base58,
    Z85,
}

#[derive(clap::Args)]
pub struct Options {
    #[arg(short, long, help = "Decode input")]
    decode: bool,
    #[arg(short, long, help = "Ignore non-alphabet characters when decoding")]
    ignore_garbage: bool,
    #[arg(
        short,
        long,
        default_value_t = 76,
        value_name = "COLS",
        help = "Wrap encoded lines at COLS characters; 0 disables wrapping"
    )]
    wrap: usize,
    #[arg(
        default_value = "-",
        value_name = "FILE",
        help = "Input file, or - for standard input"
    )]
    file: PathBuf,
}

impl Format {
    const fn alphabet(self) -> &'static [u8] {
        match self {
            Self::Base64 => b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/",
            Self::Base64Url => b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_",
            Self::Base32 => b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567",
            Self::Base32Hex => b"0123456789ABCDEFGHIJKLMNOPQRSTUV",
            Self::Base16 => b"0123456789ABCDEF",
            Self::Base2Msbf | Self::Base2Lsbf => b"01",
            Self::Base58 => BASE58,
            Self::Z85 => Z85,
        }
    }

    fn values(self) -> [u8; 256] {
        let mut table = [u8::MAX; 256];
        for (byte, value) in self.alphabet().iter().zip(0_u8..) {
            if let Some(slot) = table.get_mut(usize::from(*byte)) {
                *slot = value;
            }
            if self == Self::Base16
                && byte.is_ascii_alphabetic()
                && let Some(slot) = table.get_mut(usize::from(byte.to_ascii_lowercase()))
            {
                *slot = value;
            }
        }
        table
    }
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid input")
}

struct Wrapped<'a> {
    out: &'a mut dyn Write,
    width: usize,
    column: usize,
}

impl Wrapped<'_> {
    fn write(&mut self, mut bytes: &[u8]) -> io::Result<()> {
        if self.width == 0 {
            return self.out.write_all(bytes);
        }
        while !bytes.is_empty() {
            let (line, rest) =
                bytes.split_at(bytes.len().min(self.width.saturating_sub(self.column)));
            self.out.write_all(line)?;
            self.column = self.column.saturating_add(line.len());
            if self.column == self.width {
                self.out.write_all(b"\n")?;
                self.column = 0;
            }
            bytes = rest;
        }
        Ok(())
    }
    fn finish(&mut self) -> io::Result<()> {
        if self.column != 0 {
            self.out.write_all(b"\n")?;
        }
        Ok(())
    }
}

const BLOCK: usize = 60 * 1024;

fn encode(format: Format, input: &mut dyn Read, out: &mut Wrapped<'_>) -> io::Result<()> {
    if format == Format::Base58 {
        let mut bytes = Vec::new();
        input.read_to_end(&mut bytes)?;
        let leading = bytes.iter().take_while(|&&b| b == 0).count();
        let mut encoded = vec![b'1'; leading];
        if leading != bytes.len() {
            for digit in BigUint::from_bytes_be(&bytes).to_radix_be(58) {
                encoded.push(*BASE58.get(usize::from(digit)).ok_or_else(invalid)?);
            }
        }
        out.write(&encoded)?;
    } else {
        let mut bytes = Vec::with_capacity(BLOCK);
        let mut encoded = String::new();
        loop {
            bytes.clear();
            input
                .take(BLOCK.try_into().map_err(io::Error::other)?)
                .read_to_end(&mut bytes)?;
            if bytes.is_empty() {
                break;
            }
            encoded.clear();
            match format {
                Format::Base64 => BASE64.encode_append(&bytes, &mut encoded),
                Format::Base64Url => BASE64URL.encode_append(&bytes, &mut encoded),
                Format::Base32 => BASE32.encode_append(&bytes, &mut encoded),
                Format::Base32Hex => BASE32HEX.encode_append(&bytes, &mut encoded),
                Format::Base16 => HEXUPPER.encode_append(&bytes, &mut encoded),
                Format::Base2Msbf | Format::Base2Lsbf => {
                    for byte in &bytes {
                        let value = if format == Format::Base2Lsbf {
                            byte.reverse_bits()
                        } else {
                            *byte
                        };
                        for shift in (0..8).rev() {
                            encoded.push(if value & (1 << shift) == 0 { '0' } else { '1' });
                        }
                    }
                }
                Format::Z85 => {
                    let (groups, rest) = bytes.as_chunks::<4>();
                    if !rest.is_empty() {
                        return Err(invalid());
                    }
                    for group in groups {
                        let mut n = u32::from_be_bytes(*group);
                        let mut digits = [0; 5];
                        for digit in digits.iter_mut().rev() {
                            *digit = *Z85
                                .get(usize::try_from(n % 85).map_err(io::Error::other)?)
                                .ok_or_else(invalid)?;
                            n /= 85;
                        }
                        encoded.push_str(std::str::from_utf8(&digits).map_err(io::Error::other)?);
                    }
                }
                Format::Base58 => return Err(invalid()),
            }
            out.write(encoded.as_bytes())?;
        }
    }
    out.finish()
}

#[derive(Default)]
struct Bits {
    value: u16,
    count: u8,
    symbols: u8,
    padding: u8,
}

impl Bits {
    fn push(
        &mut self,
        byte: u8,
        value: u8,
        format: Format,
        output: &mut Vec<u8>,
    ) -> io::Result<()> {
        let (width, quantum): (u8, u8) = match format {
            Format::Base64 | Format::Base64Url => (6, 4),
            Format::Base32 | Format::Base32Hex => (5, 8),
            Format::Base16 => (4, 2),
            Format::Base2Msbf | Format::Base2Lsbf => (1, 8),
            _ => return Err(invalid()),
        };
        if self.padding > 0 {
            if byte != b'=' {
                return Err(invalid());
            }
            self.padding = self.padding.saturating_sub(1);
        } else if byte == b'=' {
            if width < 5 || self.symbols == 0 || self.count >= width || self.value != 0 {
                return Err(invalid());
            }
            self.padding = quantum.saturating_sub(self.symbols).saturating_sub(1);
            self.symbols = 0;
            self.count = 0;
        } else {
            if value == u8::MAX {
                return Err(invalid());
            }
            self.value = (self.value << width) | u16::from(value);
            self.count = self.count.saturating_add(width);
            self.symbols = self.symbols.saturating_add(1);
            if self.symbols == quantum {
                self.symbols = 0;
            }
            if self.count >= 8 {
                self.count = self.count.saturating_sub(8);
                let out = u8::try_from(self.value >> self.count).map_err(io::Error::other)?;
                output.push(if format == Format::Base2Lsbf {
                    out.reverse_bits()
                } else {
                    out
                });
                self.value &= (1_u16 << self.count).saturating_sub(1);
            }
        }
        Ok(())
    }
}

fn decode(
    format: Format,
    ignore: bool,
    input: &mut dyn Read,
    out: &mut dyn Write,
) -> io::Result<()> {
    let table = format.values();
    let mut bits = Bits::default();
    let mut z85 = Vec::with_capacity(5);
    let mut base58 = Vec::new();
    let mut buffer = vec![0; BLOCK];
    let mut output = Vec::with_capacity(BLOCK);
    loop {
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        output.clear();
        for &byte in buffer.get(..n).ok_or_else(invalid)? {
            let value = table.get(usize::from(byte)).copied().unwrap_or(u8::MAX);
            let pad = byte == b'='
                && matches!(
                    format,
                    Format::Base64 | Format::Base64Url | Format::Base32 | Format::Base32Hex
                );
            if byte == b'\n' || ignore && value == u8::MAX && !pad {
                continue;
            }
            if value == u8::MAX && !pad {
                out.write_all(&output)?;
                return Err(invalid());
            }
            match format {
                Format::Base58 => base58.push(value),
                Format::Z85 => {
                    z85.push(value);
                    if z85.len() == 5 {
                        let block = z85.iter().try_fold(0_u32, |acc, &digit| {
                            acc.checked_mul(85)?.checked_add(u32::from(digit))
                        });
                        let Some(block) = block else {
                            out.write_all(&output)?;
                            return Err(invalid());
                        };
                        output.extend_from_slice(&block.to_be_bytes());
                        z85.clear();
                    }
                }
                _ => {
                    if let Err(error) = bits.push(byte, value, format, &mut output) {
                        out.write_all(&output)?;
                        return Err(error);
                    }
                }
            }
        }
        out.write_all(&output)?;
    }
    if format == Format::Base58 {
        let leading = base58.iter().take_while(|&&b| b == 0).count();
        out.write_all(&vec![0; leading])?;
        if leading != base58.len() {
            let value = BigUint::from_radix_be(&base58, 58).ok_or_else(invalid)?;
            out.write_all(&value.to_bytes_be())?;
        }
    }
    let width = match format {
        Format::Base64 | Format::Base64Url => 6,
        Format::Base32 | Format::Base32Hex => 5,
        _ => 1,
    };
    if !z85.is_empty() || bits.padding != 0 || bits.value != 0 || bits.count >= width {
        return Err(invalid());
    }
    Ok(())
}

/// Transform an input file or standard input using the selected alphabet.
pub fn run(format: Format, options: &Options, name: &str) -> ExitCode {
    let input: io::Result<Box<dyn Read>> = if options.file == Path::new("-") {
        Ok(Box::new(io::stdin().lock()))
    } else {
        File::open(&options.file).map(|f| -> Box<dyn Read> { Box::new(f) })
    };
    let mut output = io::BufWriter::new(io::stdout().lock());
    let result = input.and_then(|mut source| {
        if options.decode {
            decode(format, options.ignore_garbage, &mut *source, &mut output)
        } else {
            encode(
                format,
                &mut *source,
                &mut Wrapped {
                    out: &mut output,
                    width: options.wrap,
                    column: 0,
                },
            )
        }
    });
    let flushed = output.flush();
    match result.and(flushed) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{name}: {error}");
            ExitCode::FAILURE
        }
    }
}
