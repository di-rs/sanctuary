use clap::{ArgGroup, Parser};
use cli_schema::Schema;
use object::{
    Object, ObjectSection, ObjectSymbol, SectionFlags, SectionKind, SymbolFlags, SymbolKind,
    SymbolSection, elf,
};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about, group(ArgGroup::new("filter").args(["undefined_only","defined_only"])),group(ArgGroup::new("order").args(["numeric_sort","no_sort"])))]
#[expect(
    clippy::struct_excessive_bools,
    reason = "The flags independently select or format object symbols"
)]
struct Args {
    #[arg(short = 'u', long, help = "List undefined symbols")]
    undefined_only: bool,
    #[arg(long, help = "List only defined symbols")]
    defined_only: bool,
    #[arg(short = 'g', long, help = "List external symbols")]
    extern_only: bool,
    #[arg(short = 'D', long, help = "Read the dynamic symbol table")]
    dynamic: bool,
    #[arg(short = 'n', long, help = "Sort by address")]
    numeric_sort: bool,
    #[arg(short = 'p', long, help = "Keep symbol-table order")]
    no_sort: bool,
    #[arg(short = 'r', long, help = "Reverse the sorted output")]
    reverse_sort: bool,
    #[arg(short = 'j', long, help = "Print only symbol names")]
    just_symbols: bool,
    #[arg(
        value_name = "FILE",
        default_value = "a.out",
        help = "ELF objects, executables or shared libraries"
    )]
    files: Vec<PathBuf>,
}

struct Symbol<'a> {
    name: &'a [u8],
    value: Option<u64>,
    kind: u8,
}

fn classify<'data>(file: &object::File<'data>, sym: &impl ObjectSymbol<'data>) -> io::Result<u8> {
    if let SymbolFlags::Elf { st_info, .. } = sym.flags() {
        if st_info.st_type() == elf::STT_GNU_IFUNC {
            return Ok(b'i');
        }
        if st_info.st_bind() == elf::STB_GNU_UNIQUE {
            return Ok(b'u');
        }
    }
    if sym.is_weak() {
        let class = if sym.kind() == SymbolKind::Data {
            b'V'
        } else {
            b'W'
        };
        return Ok(if sym.is_undefined() {
            class.to_ascii_lowercase()
        } else {
            class
        });
    }
    let class = match sym.section() {
        SymbolSection::Undefined => b'U',
        SymbolSection::Absolute => b'A',
        SymbolSection::Common => b'C',
        SymbolSection::Section(idx) => {
            let section = file.section_by_index(idx).map_err(io::Error::other)?;
            match section.kind() {
                SectionKind::Text => b'T',
                SectionKind::Data | SectionKind::Tls => b'D',
                SectionKind::ReadOnlyData | SectionKind::ReadOnlyString => b'R',
                SectionKind::UninitializedData | SectionKind::UninitializedTls => b'B',
                _ => {
                    if matches!(section.flags(),SectionFlags::Elf { sh_flags, .. } if sh_flags.contains(elf::SHF_ALLOC))
                    {
                        b'R'
                    } else {
                        b'N'
                    }
                }
            }
        }
        _ => b'?',
    };
    Ok(if sym.is_local() {
        class.to_ascii_lowercase()
    } else {
        class
    })
}

fn collect<'data, S: ObjectSymbol<'data>>(
    file: &object::File<'data>,
    symbols: impl Iterator<Item = S>,
    args: &Args,
) -> io::Result<Vec<Symbol<'data>>> {
    let mut values = Vec::new();
    for sym in symbols {
        if matches!(sym.kind(), SymbolKind::Section | SymbolKind::File)
            || (args.extern_only && sym.is_local())
            || (args.undefined_only && !sym.is_undefined())
            || (args.defined_only && sym.is_undefined())
        {
            continue;
        }
        let name = sym.name_bytes().map_err(io::Error::other)?;
        if name.is_empty() {
            continue;
        }
        let kind = classify(file, &sym)?;
        let value = match sym.section() {
            SymbolSection::Common => Some(sym.size()),
            SymbolSection::Undefined => None,
            _ => Some(sym.address()),
        };
        values.push(Symbol { name, value, kind });
    }
    if !args.no_sort {
        values.sort_unstable_by(|a, b| {
            let order = if args.numeric_sort {
                a.value.cmp(&b.value).then_with(|| a.name.cmp(b.name))
            } else {
                a.name.cmp(b.name)
            };
            if args.reverse_sort {
                order.reverse()
            } else {
                order
            }
        });
    }
    Ok(values)
}

fn inspect(path: &Path, args: &Args, out: &mut impl Write) -> io::Result<()> {
    let bytes = fs::read(path)?;
    let file = object::File::parse(bytes.as_slice()).map_err(io::Error::other)?;
    let syms = if args.dynamic {
        collect(&file, file.dynamic_symbols(), args)?
    } else {
        collect(&file, file.symbols(), args)?
    };
    if args.files.len() > 1 {
        out.write_all(b"\n")?;
        out.write_all(path.as_os_str().as_encoded_bytes())?;
        out.write_all(b":\n")?;
    }
    let width = if file.is_64() { 16 } else { 8 };
    for sym in syms {
        if !args.just_symbols {
            if let Some(value) = sym.value {
                write!(out, "{value:0width$x} ")?;
            } else {
                write!(out, "{:width$} ", "")?;
            }
            out.write_all(&[sym.kind, b' '])?;
        }
        out.write_all(sym.name)?;
        out.write_all(b"\n")?;
    }
    Ok(())
}

fn run(args: &Args) -> io::Result<bool> {
    let mut ok = true;
    let mut out = io::BufWriter::new(io::stdout().lock());
    for path in &args.files {
        if let Err(error) = inspect(path, args, &mut out) {
            eprintln!("nm: {}: {error}", path.display());
            ok = false;
        }
    }
    out.flush()?;
    Ok(ok)
}

fn main() -> ExitCode {
    Args::run(|| match run(&Args::parse()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("nm: {error}");
            ExitCode::FAILURE
        }
    })
}
