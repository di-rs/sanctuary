use bstr::ByteSlice;
use sha2::Digest;
use std::{
    borrow::Cow,
    ffi::{OsStr, OsString},
    fs::File,
    io::{self, BufRead, BufReader, BufWriter, Write},
    path::Path,
    process::ExitCode,
};

pub use sha2::{Sha224, Sha256, Sha384, Sha512};

#[derive(clap::Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each switch is independently exposed by the GNU checksum command interface."
)]
pub struct Options {
    #[arg(short, long, conflicts_with = "text", help = "Mark input as binary")]
    binary: bool,
    #[arg(
        short,
        long,
        conflicts_with = "tag",
        help = "Mark input as text (default)"
    )]
    text: bool,
    #[arg(long, help = "Print BSD-style tagged records")]
    tag: bool,
    #[arg(short = 'z', long, help = "Terminate records with NUL")]
    zero: bool,
    #[arg(short, long, conflicts_with_all = ["binary", "text", "tag", "zero"], help = "Check files listed in checksum manifests")]
    check: bool,
    #[arg(
        long,
        requires = "check",
        conflicts_with = "status",
        help = "Print only failed checks"
    )]
    quiet: bool,
    #[arg(long, requires = "check", help = "Suppress per-file results")]
    status: bool,
    #[arg(
        long,
        requires = "check",
        help = "Fail on improperly formatted records"
    )]
    strict: bool,
    #[arg(
        short,
        long,
        requires = "check",
        help = "Identify improperly formatted lines"
    )]
    warn: bool,
    #[arg(long, requires = "check", help = "Skip missing files")]
    ignore_missing: bool,
    #[arg(
        value_name = "FILE",
        default_value = "-",
        help = "Input files, or - for standard input"
    )]
    files: Vec<OsString>,
}

fn input(name: &OsStr) -> io::Result<Box<dyn BufRead>> {
    if name == "-" {
        Ok(Box::new(io::stdin().lock()))
    } else {
        Ok(Box::new(BufReader::with_capacity(
            64 * 1024,
            File::open(name)?,
        )))
    }
}

fn hash<D: Digest>(reader: &mut dyn BufRead) -> io::Result<String> {
    let mut digest = D::new();
    loop {
        let bytes = reader.fill_buf()?;
        if bytes.is_empty() {
            return Ok(hex::encode(digest.finalize()));
        }
        let count = bytes.len();
        digest.update(bytes);
        reader.consume(count);
    }
}

fn escaped(name: &[u8]) -> Cow<'_, [u8]> {
    if !name.iter().any(|b| matches!(b, b'\n' | b'\r' | b'\\')) {
        return Cow::Borrowed(name);
    }
    let mut output = Vec::with_capacity(name.len());
    for byte in name {
        match byte {
            b'\n' => output.extend_from_slice(b"\\n"),
            b'\r' => output.extend_from_slice(b"\\r"),
            b'\\' => output.extend_from_slice(b"\\\\"),
            _ => output.push(*byte),
        }
    }
    Cow::Owned(output)
}

fn unescaped(name: &[u8]) -> Option<Vec<u8>> {
    let mut output = Vec::with_capacity(name.len());
    let mut input = name.iter().copied();
    while let Some(byte) = input.next() {
        output.push(if byte == b'\\' {
            match input.next()? {
                b'n' => b'\n',
                b'r' => b'\r',
                b'\\' => b'\\',
                _ => return None,
            }
        } else {
            byte
        });
    }
    Some(output)
}

fn write_record(
    out: &mut dyn Write,
    options: &Options,
    label: &str,
    digest: &str,
    name: &[u8],
) -> io::Result<()> {
    let name = if options.zero {
        Cow::Borrowed(name)
    } else {
        escaped(name)
    };
    if matches!(name, Cow::Owned(_)) {
        out.write_all(b"\\")?;
    }
    if options.tag {
        write!(out, "{label} (")?;
        out.write_all(&name)?;
        write!(out, ") = {digest}")?;
    } else {
        write!(out, "{digest} ")?;
        out.write_all(if options.binary { b"*" } else { b" " })?;
        out.write_all(&name)?;
    }
    out.write_all(if options.zero { b"\0" } else { b"\n" })
}

struct Algorithm<'a> {
    name: &'a str,
    widths: std::ops::RangeInclusive<usize>,
}

impl Algorithm<'_> {
    fn label(&self, bytes: usize) -> Cow<'_, str> {
        if bytes == *self.widths.end() {
            Cow::Borrowed(self.name)
        } else {
            Cow::Owned(format!("{}-{}", self.name, bytes.saturating_mul(8)))
        }
    }
}

fn record<'a>(line: &'a [u8], algorithm: &Algorithm<'_>) -> Option<(&'a [u8], Cow<'a, [u8]>)> {
    let plain = line.strip_prefix(b"\\");
    let line = plain.unwrap_or(line);
    let (digest, name) = if line.starts_with(algorithm.name.as_bytes()) {
        let (record, digest) = line.rsplit_once_str(b") = ")?;
        let tag = algorithm.label(digest.len() / 2);
        let name = record.strip_prefix(tag.as_bytes())?.strip_prefix(b" (")?;
        (digest, name)
    } else {
        let (digest, name) = line.split_once_str(b" ")?;
        (
            digest,
            name.strip_prefix(b" ")
                .or_else(|| name.strip_prefix(b"*"))?,
        )
    };
    if !digest.len().is_multiple_of(2)
        || !algorithm.widths.contains(&(digest.len() / 2))
        || !digest.iter().all(u8::is_ascii_hexdigit)
        || name.is_empty()
    {
        return None;
    }
    let name = if plain.is_some() {
        Cow::Owned(unescaped(name)?)
    } else {
        Cow::Borrowed(name)
    };
    Some((digest, name))
}

fn verify(
    reader: &mut dyn BufRead,
    manifest: &OsStr,
    options: &Options,
    algorithm: &Algorithm<'_>,
    hash: &impl Fn(&mut dyn BufRead, usize) -> io::Result<String>,
    out: &mut dyn Write,
) -> io::Result<bool> {
    let mut checked = false;
    let mut valid = true;
    let mut bad_lines = 0_usize;
    for (index, line) in reader.split(b'\n').enumerate() {
        let line = match line {
            Ok(line) => line,
            Err(error) => {
                eprintln!("{}: {error}", Path::new(manifest).display());
                return Ok(false);
            }
        };
        let line = line.strip_suffix(b"\r").unwrap_or(&line);
        if line.is_empty() || line.starts_with(b"#") {
            continue;
        }
        let parsed =
            record(line, algorithm).filter(|(_, name)| manifest != "-" || name.as_ref() != b"-");
        let Some((expected, name)) = parsed else {
            bad_lines = bad_lines.saturating_add(1);
            if options.warn {
                eprintln!(
                    "{}: line {}: improperly formatted checksum",
                    Path::new(manifest).display(),
                    index.saturating_add(1)
                );
            }
            continue;
        };
        let path = name.to_os_str().map_err(io::Error::other)?;
        let result = input(path).and_then(|mut source| hash(&mut *source, expected.len() / 2));
        let status = match result {
            Ok(actual) if expected.eq_ignore_ascii_case(actual.as_bytes()) => "OK",
            Ok(_) => "FAILED",
            Err(error) if error.kind() == io::ErrorKind::NotFound && options.ignore_missing => {
                continue;
            }
            Err(error) => {
                if !options.status {
                    eprintln!("{}: {error}", Path::new(path).display());
                }
                "FAILED open or read"
            }
        };
        checked = true;
        let matched = status == "OK";
        valid &= matched;
        if !(options.status || options.quiet && matched) {
            let name = escaped(&name);
            if matches!(name, Cow::Owned(_)) {
                out.write_all(b"\\")?;
            }
            out.write_all(&name)?;
            writeln!(out, ": {status}")?;
        }
    }
    if !checked || (bad_lines > 0 && !options.status) {
        eprintln!(
            "{}: {}",
            Path::new(manifest).display(),
            if checked {
                "improperly formatted checksum lines"
            } else {
                "no file was verified"
            }
        );
    }
    Ok(checked && valid && (!options.strict || bad_lines == 0))
}

/// Compute or verify the digests selected by this executable.
///
/// # Errors
/// Returns an error when the command cannot write its results.
pub fn run<D: Digest>(label: &str, options: &Options) -> io::Result<ExitCode> {
    let bytes = <D as Digest>::output_size();
    run_with(label, bytes, bytes..=bytes, options, |reader, _| {
        hash::<D>(reader)
    })
}

/// Compute or verify checksums with a caller-supplied digest function.
///
/// # Errors
/// Returns an error for an invalid digest width or a failed output write.
pub fn run_with(
    label: &str,
    bytes: usize,
    widths: std::ops::RangeInclusive<usize>,
    options: &Options,
    hash: impl Fn(&mut dyn BufRead, usize) -> io::Result<String>,
) -> io::Result<ExitCode> {
    if !widths.contains(&bytes) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid digest length",
        ));
    }
    let algorithm = Algorithm {
        name: label,
        widths,
    };
    let tag = algorithm.label(bytes);
    let mut out = BufWriter::new(io::stdout().lock());
    let mut valid = true;
    for name in &options.files {
        let mut reader = match input(name) {
            Ok(reader) => reader,
            Err(error) => {
                eprintln!("{}: {error}", Path::new(name).display());
                valid = false;
                continue;
            }
        };
        if options.check {
            valid &= verify(&mut *reader, name, options, &algorithm, &hash, &mut out)?;
        } else {
            match hash(&mut *reader, bytes) {
                Ok(digest) => {
                    write_record(&mut out, options, &tag, &digest, name.as_encoded_bytes())?;
                }
                Err(error) => {
                    eprintln!("{}: {error}", Path::new(name).display());
                    valid = false;
                }
            }
        }
    }
    out.flush()?;
    Ok(if valid {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
