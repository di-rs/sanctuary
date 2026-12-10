mod header;

use clap::{ArgAction, Parser};
use cli_schema::Schema;
use object::{Object, ObjectSection, SectionIndex};
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about, disable_help_flag = true)]
struct Args {
    #[arg(long,action=ArgAction::Help,help="Print help")]
    help: Option<bool>,
    #[arg(short = 'h', long, help = "Print the ELF file header")]
    file_header: bool,
    #[arg(
        short = 'x',
        long,
        value_name = "SECTION",
        help = "Dump section bytes and printable characters"
    )]
    hex_dump: Vec<String>,
    #[arg(
        short = 'p',
        long,
        value_name = "SECTION",
        help = "Dump NUL-separated section strings"
    )]
    string_dump: Vec<String>,
    #[arg(short = 'W', long, help = "Print wide output")]
    wide: bool,
    #[arg(
        required = true,
        value_name = "FILE",
        help = "ELF objects, executables or shared libraries"
    )]
    files: Vec<PathBuf>,
}

const fn printable(b: u8) -> u8 {
    if b.is_ascii_graphic() || b == b' ' {
        b
    } else {
        b'.'
    }
}

fn hex(data: &[u8], mut address: u64, out: &mut impl Write) -> io::Result<()> {
    for row in data.chunks(16) {
        write!(out, "0x{address:08x} ")?;
        for group in row.chunks(4) {
            for b in group {
                write!(out, "{b:02x}")?;
            }
            out.write_all(b" ")?;
        }
        let used = row
            .len()
            .saturating_mul(2)
            .saturating_add(row.len().div_ceil(4));
        for _ in used..36 {
            out.write_all(b" ")?;
        }
        for b in row {
            out.write_all(&[printable(*b)])?;
        }
        out.write_all(b"\n")?;
        address = address
            .checked_add(16)
            .ok_or_else(|| io::Error::other("section address overflow"))?;
    }
    Ok(())
}

fn strings(data: &[u8], out: &mut impl Write) -> io::Result<()> {
    let mut offset = 0usize;
    for part in data.split(|b| *b == 0) {
        if !part.is_empty() {
            write!(out, "[{offset:6x}] ")?;
            for b in part {
                out.write_all(&[printable(*b)])?;
            }
            out.write_all(b"\n")?;
        }
        offset = offset.saturating_add(part.len()).saturating_add(1);
    }
    Ok(())
}

fn inspect(path: &Path, args: &Args, out: &mut impl Write) -> io::Result<()> {
    let raw = fs::read(path)?;
    let file = object::File::parse(raw.as_slice()).map_err(io::Error::other)?;
    if args.files.len() > 1 {
        out.write_all(b"\nFile: ")?;
        out.write_all(path.as_os_str().as_encoded_bytes())?;
        out.write_all(b"\n")?;
    }
    if args.file_header {
        let magic = raw
            .get(..16)
            .ok_or_else(|| io::Error::other("truncated ELF magic"))?;
        match &file {
            object::File::Elf32(f) => header::print(f, magic, out)?,
            object::File::Elf64(f) => header::print(f, magic, out)?,
            _ => return Err(io::Error::other("expected an ELF file")),
        }
    }
    for (wanted, mode) in [(&args.string_dump, "String"), (&args.hex_dump, "Hex")] {
        for selector in wanted {
            let sec = selector.parse::<usize>().map_or_else(
                |_| file.section_by_name(selector),
                |index| file.section_by_index(SectionIndex(index)).ok(),
            );
            let Some(section) = sec else {
                eprintln!(
                    "readelf: warning: '{}': could not find section '{selector}'",
                    path.display()
                );
                continue;
            };
            let name = section.name_bytes().map_err(io::Error::other)?;
            write!(out, "\n{mode} dump of section '")?;
            out.write_all(name)?;
            out.write_all(b"':\n")?;
            let data = section.data().map_err(io::Error::other)?;
            if mode == "Hex" {
                hex(data, section.address(), out)?;
            } else {
                strings(data, out)?;
            }
        }
    }
    Ok(())
}

fn run(args: &Args) -> io::Result<bool> {
    if !args.file_header && args.string_dump.is_empty() && args.hex_dump.is_empty() {
        return Err(io::Error::other("select -h, -x SECTION, or -p SECTION"));
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    let mut ok = true;
    for path in &args.files {
        if let Err(error) = inspect(path, args, &mut out) {
            eprintln!("readelf: {}: {error}", path.display());
            ok = false;
        }
    }
    out.flush()?;
    Ok(ok)
}

fn main() -> ExitCode {
    Args::run(|| {
        let args = if env::args_os().skip(1).eq(["-h"]) {
            Args::parse_from(["readelf", "--help"])
        } else {
            Args::parse()
        };
        match run(&args) {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::FAILURE,
            Err(error) => {
                eprintln!("readelf: {error}");
                ExitCode::FAILURE
            }
        }
    })
}
