use clap::{ArgAction, Parser};
use cli_schema::Schema;
use object::{Architecture, Object, ObjectSection, SectionFlags, SectionKind, elf};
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
    #[arg(
        short = 'f',
        long,
        help = "Display file format, architecture, and start address"
    )]
    file_headers: bool,
    #[arg(short = 'h', long, help = "Display section headers")]
    section_headers: bool,
    #[arg(short = 's', long, help = "Hex dump section contents")]
    full_contents: bool,
    #[arg(
        short = 'j',
        long,
        value_name = "NAME",
        help = "Show only sections with this name"
    )]
    section: Vec<String>,
    #[arg(
        required = true,
        value_name = "FILE",
        help = "ELF objects, executables or shared libraries"
    )]
    files: Vec<PathBuf>,
}

fn architecture(obj: &object::File<'_>) -> io::Result<(&'static str, &'static str)> {
    let be = !obj.is_little_endian();
    match obj.architecture() {
        Architecture::I386 => Ok(("elf32-i386", "i386")),
        Architecture::X86_64 => Ok(("elf64-x86-64", "x86_64")),
        Architecture::Aarch64 if be => Ok(("elf64-bigaarch64", "aarch64_be")),
        Architecture::Aarch64 => Ok(("elf64-littleaarch64", "aarch64")),
        Architecture::Arm if be => Ok(("elf32-bigarm", "armeb")),
        Architecture::Arm => Ok(("elf32-littlearm", "arm")),
        Architecture::Riscv32 => Ok(("elf32-littleriscv", "riscv32")),
        Architecture::Riscv64 => Ok(("elf64-littleriscv", "riscv64")),
        _ => Err(io::Error::other("unsupported ELF machine")),
    }
}

fn contents<'data>(out: &mut impl Write, sec: &impl ObjectSection<'data>) -> io::Result<()> {
    if sec.size() == 0 {
        return Ok(());
    }
    out.write_all(b"Contents of section ")?;
    out.write_all(sec.name_bytes().map_err(io::Error::other)?)?;
    out.write_all(b":\n")?;
    let mut offset = sec.address();
    if sec.file_range().is_none() {
        writeln!(
            out,
            "<skipping contents of bss section at [{offset:04x}, {:04x})>",
            offset
                .checked_add(sec.size())
                .ok_or_else(|| io::Error::other("section address overflow"))?
        )?;
        return Ok(());
    }
    for row in sec.data().map_err(io::Error::other)?.chunks(16) {
        write!(out, " {offset:04x} ")?;
        for part in row.chunks(4) {
            for b in part {
                write!(out, "{b:02x}")?;
            }
            out.write_all(b" ")?;
        }
        let used = row
            .len()
            .saturating_mul(2)
            .saturating_add(row.len().div_ceil(4));
        for _ in used..37 {
            out.write_all(b" ")?;
        }
        for b in row {
            out.write_all(&[if b.is_ascii_graphic() || *b == b' ' {
                *b
            } else {
                b'.'
            }])?;
        }
        out.write_all(b"\n")?;
        offset = offset.saturating_add(16);
    }
    Ok(())
}

fn inspect(path: &Path, args: &Args, matched: &mut [bool], out: &mut impl Write) -> io::Result<()> {
    let bytes = fs::read(path)?;
    let obj = object::File::parse(bytes.as_slice()).map_err(io::Error::other)?;
    let (format, arch) = architecture(&obj)?;
    let width = if obj.is_64() { 16 } else { 8 };
    out.write_all(b"\n")?;
    out.write_all(path.as_os_str().as_encoded_bytes())?;
    writeln!(out, ":\tfile format {format}")?;
    if args.file_headers {
        writeln!(
            out,
            "architecture: {arch}\nstart address: 0x{:0width$x}",
            obj.entry()
        )?;
    }
    if !(args.section_headers || args.full_contents) {
        return Ok(());
    }
    let mut selected = Vec::new();
    for section in obj.sections() {
        let name = section.name_bytes().map_err(io::Error::other)?;
        if args.section.is_empty() || args.section.iter().any(|s| s.as_bytes() == name) {
            selected.push((section, name));
        }
    }
    if args.section_headers {
        let longest = selected
            .iter()
            .map(|(_, name)| name.len())
            .max()
            .unwrap_or(0)
            .max(13);
        writeln!(
            out,
            "\nSections:\nIdx {:longest$} Size     {:width$} Type",
            "Name", "VMA"
        )?;
        if args.section.is_empty() {
            writeln!(out, "  0 {:longest$} 00000000 {:0width$x} ", "", 0)?;
        }
        for (sec, name) in &selected {
            let ty = match sec.kind() {
                SectionKind::Text => "TEXT",
                SectionKind::UninitializedData | SectionKind::UninitializedTls => "BSS",
                _ if matches!(sec.flags(),SectionFlags::Elf{sh_flags} if sh_flags & u64::from(elf::SHF_ALLOC) !=0) => {
                    "DATA"
                }
                _ => "",
            };
            write!(out, "{:3} ", sec.index().0)?;
            out.write_all(name)?;
            for _ in name.len()..longest {
                out.write_all(b" ")?;
            }
            writeln!(out, " {:08x} {:0width$x} {ty}", sec.size(), sec.address())?;
        }
    }
    if args.full_contents {
        for (section, _) in &selected {
            contents(out, section)?;
        }
    }
    for (found, name) in matched.iter_mut().zip(&args.section) {
        *found |= selected
            .iter()
            .any(|(_, member)| *member == name.as_bytes());
    }
    Ok(())
}

fn run(args: &Args) -> io::Result<bool> {
    if !(args.file_headers || args.section_headers || args.full_contents) {
        return Err(io::Error::other("select -f, -h, or -s"));
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    let mut success = true;
    let mut matched = vec![false; args.section.len()];
    for file in &args.files {
        if let Err(error) = inspect(file, args, &mut matched, &mut out) {
            eprintln!("objdump: {}: {error}", file.display());
            success = false;
        }
    }
    if args.section_headers || args.full_contents {
        for (found, name) in matched.into_iter().zip(&args.section) {
            if !found {
                eprintln!(
                    "objdump: warning: section '{name}' mentioned in a -j/--section option, but not found in any input file"
                );
            }
        }
    }
    out.flush()?;
    Ok(success)
}

fn main() -> ExitCode {
    Args::run(|| {
        let args = if env::args_os().skip(1).eq(["-h"]) {
            Args::parse_from(["objdump", "--help"])
        } else {
            Args::parse()
        };
        match run(&args) {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::FAILURE,
            Err(error) => {
                eprintln!("objdump: {error}");
                ExitCode::FAILURE
            }
        }
    })
}
