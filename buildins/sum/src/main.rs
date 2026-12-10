use clap::Parser;
use cli_schema::Schema;
use std::{
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'r',
        overrides_with = "sysv",
        help = "Use the BSD checksum and 1024-byte blocks"
    )]
    bsd: bool,
    #[arg(
        short,
        long,
        overrides_with = "bsd",
        help = "Use the System V checksum and 512-byte blocks"
    )]
    sysv: bool,
    #[arg(value_name = "FILE", help = "Input files; a dash reads standard input")]
    files: Vec<PathBuf>,
}

fn checksum(mut reader: impl BufRead, sysv: bool) -> io::Result<(u32, u64)> {
    let mut bsd_sum = 0_u16;
    let mut sysv_sum = 0_u32;
    let mut length = 0_u64;
    loop {
        let bytes = reader.fill_buf()?;
        let size = bytes.len();
        if size == 0 {
            break;
        }
        if sysv {
            sysv_sum = bytes
                .iter()
                .fold(sysv_sum, |crc, &byte| crc.wrapping_add(u32::from(byte)));
        } else {
            bsd_sum = bytes.iter().fold(bsd_sum, |crc, &byte| {
                crc.rotate_right(1).wrapping_add(u16::from(byte))
            });
        }
        length = length
            .checked_add(u64::try_from(size).map_err(io::Error::other)?)
            .ok_or_else(|| io::Error::other("input too large"))?;
        reader.consume(size);
    }
    if sysv {
        let fold = |value: u32| (value & 0xffff).wrapping_add(value >> 16);
        Ok((fold(fold(sysv_sum)), length.div_ceil(512)))
    } else {
        Ok((u32::from(bsd_sum), length.div_ceil(1024)))
    }
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let mut output = io::BufWriter::new(io::stdout().lock());
        let mut status = ExitCode::SUCCESS;
        for (name, input) in cli_input::named_inputs(&args.files) {
            match input.and_then(|reader| checksum(reader, args.sysv)) {
                Ok((crc, blocks)) => {
                    if args.sysv {
                        write!(output, "{crc} {blocks}")?;
                    } else {
                        write!(output, "{crc:05} {blocks:5}")?;
                    }
                    if let Some(path) = name {
                        output.write_all(b" ")?;
                        output.write_all(path.as_os_str().as_encoded_bytes())?;
                    }
                    output.write_all(b"\n")?;
                }
                Err(error) => {
                    eprintln!(
                        "sum: {}: {error}",
                        name.unwrap_or_else(|| Path::new("-")).display()
                    );
                    status = ExitCode::FAILURE;
                }
            }
        }
        output.flush()?;
        Ok(status)
    })
}
