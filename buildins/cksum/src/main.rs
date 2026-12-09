use clap::Parser;
use cli_schema::Schema;
use std::{
    io::{self, BufRead, Write},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(value_name = "FILE", help = "Input files; a dash reads standard input")]
    files: Vec<PathBuf>,
}

const fn table_entry(byte: u8) -> u32 {
    let mut value = u32::from_be_bytes([byte, 0, 0, 0]);
    let mut bit = 0_u8;
    while bit < 8 {
        value = (value << 1)
            ^ if value & 0x8000_0000 == 0 {
                0
            } else {
                0x04c1_1db7
            };
        bit = bit.saturating_add(1);
    }
    value
}

const fn lookup_table() -> [u32; 256] {
    let mut table = [0; 256];
    let mut byte = 0_u8;
    let mut rest = table.as_mut_slice();
    while let [slot, tail @ ..] = rest {
        *slot = table_entry(byte);
        byte = byte.saturating_add(1);
        rest = tail;
    }
    table
}

const TABLE: [u32; 256] = lookup_table();

fn update(crc: u32, byte: u8) -> u32 {
    let [first, ..] = crc.to_be_bytes();
    let index = usize::from(first ^ byte);
    (crc << 8) ^ TABLE.get(index).copied().unwrap_or_default()
}

fn checksum(mut input: impl BufRead) -> io::Result<(u32, u64)> {
    let mut crc = 0;
    let mut length = 0_u64;
    loop {
        let bytes = input.fill_buf()?;
        let size = bytes.len();
        if size == 0 {
            break;
        }
        length = length
            .checked_add(u64::try_from(size).map_err(io::Error::other)?)
            .ok_or_else(|| io::Error::other("input too large"))?;
        crc = bytes.iter().copied().fold(crc, update);
        input.consume(size);
    }
    let mut remaining = length;
    while remaining != 0 {
        let [byte, ..] = remaining.to_le_bytes();
        crc = update(crc, byte);
        remaining >>= 8;
    }
    Ok((!crc, length))
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let mut output = io::BufWriter::new(io::stdout().lock());
        let mut status = ExitCode::SUCCESS;
        for (name, input) in cli_input::named_inputs(&args.files) {
            match input.and_then(checksum) {
                Ok((crc, length)) => {
                    write!(output, "{crc} {length}")?;
                    if let Some(path) = name {
                        output.write_all(b" ")?;
                        output.write_all(path.as_os_str().as_encoded_bytes())?;
                    }
                    output.write_all(b"\n")?;
                }
                Err(error) => {
                    let path = name.unwrap_or_else(|| std::path::Path::new("-"));
                    eprintln!("cksum: {}: {error}", path.display());
                    status = ExitCode::FAILURE;
                }
            }
        }
        output.flush()?;
        Ok(status)
    })
}
