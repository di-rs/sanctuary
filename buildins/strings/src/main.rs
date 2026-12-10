use clap::{Parser, ValueEnum};
use cli_schema::Schema;
use std::{
    io::{self, BufRead, Write},
    num::NonZeroUsize,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Clone, Copy, ValueEnum)]
enum Radix {
    D,
    O,
    X,
}

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short, long, help = "Scan all bytes of each input (the default)")]
    all: bool,
    #[arg(
        short = 'n',
        long = "bytes",
        default_value = "4",
        help = "Minimum printable run length"
    )]
    minimum: NonZeroUsize,
    #[arg(
        short = 't',
        long = "radix",
        value_enum,
        help = "Print the starting offset in decimal, octal or hexadecimal"
    )]
    radix: Option<Radix>,
    #[arg(short = 'f', long, help = "Prefix every string with its filename")]
    print_file_name: bool,
    #[arg(
        short = 'w',
        long,
        help = "Include newlines and other ASCII whitespace in runs"
    )]
    include_all_whitespace: bool,
    #[arg(value_name = "FILE", help = "Files to scan; default to standard input")]
    files: Vec<PathBuf>,
}

impl Args {
    fn scan(
        &self,
        mut reader: impl BufRead,
        name: &Path,
        output: &mut impl Write,
    ) -> io::Result<bool> {
        let mut prefix = Vec::new();
        let mut emitting = false;
        let mut offset = 0_u64;
        let mut start = 0_u64;
        loop {
            let bytes = match reader.fill_buf() {
                Ok(bytes) => bytes,
                Err(error) => {
                    if emitting {
                        output.write_all(b"\n")?;
                    }
                    eprintln!("strings: {}: {error}", name.display());
                    return Ok(false);
                }
            };
            let size = bytes.len();
            if size == 0 {
                break;
            }
            for &byte in bytes {
                if byte.is_ascii_graphic()
                    || matches!(byte, b' ' | b'\t')
                    || (self.include_all_whitespace && matches!(byte, b'\n'..=b'\r'))
                {
                    if emitting {
                        output.write_all(&[byte])?;
                    } else {
                        if prefix.is_empty() {
                            start = offset;
                        }
                        prefix.push(byte);
                        if prefix.len() == self.minimum.get() {
                            if self.print_file_name {
                                output.write_all(name.as_os_str().as_encoded_bytes())?;
                                output.write_all(b": ")?;
                            }
                            match self.radix {
                                Some(Radix::D) => write!(output, "{start:7} ")?,
                                Some(Radix::O) => write!(output, "{start:7o} ")?,
                                Some(Radix::X) => write!(output, "{start:7x} ")?,
                                None => {}
                            }
                            output.write_all(&prefix)?;
                            prefix.clear();
                            emitting = true;
                        }
                    }
                } else {
                    if emitting {
                        output.write_all(b"\n")?;
                    }
                    emitting = false;
                    prefix.clear();
                }
                offset = offset.saturating_add(1);
            }
            reader.consume(size);
        }
        if emitting {
            output.write_all(b"\n")?;
        }
        Ok(true)
    }
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let mut args = Args::parse();
        let has_operands = !args.files.is_empty();
        args.files.retain(|path| path != Path::new("-"));
        if has_operands && args.files.is_empty() {
            eprintln!("strings: missing file operand");
            return Ok(ExitCode::FAILURE);
        }
        let mut output = io::BufWriter::new(io::stdout().lock());
        let mut status = ExitCode::SUCCESS;
        for (name, reader) in cli_input::named_inputs(&args.files) {
            let path = name.unwrap_or_else(|| Path::new("{standard input}"));
            match reader {
                Ok(input) => {
                    if !args.scan(input, path, &mut output)? {
                        status = ExitCode::FAILURE;
                    }
                }
                Err(error) => {
                    eprintln!("strings: {}: {error}", path.display());
                    status = ExitCode::FAILURE;
                }
            }
        }
        output.flush()?;
        Ok(status)
    })
}
