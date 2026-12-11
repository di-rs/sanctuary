use clap::{ArgGroup, Parser};
use cli_schema::Schema;
use object::{Object, ObjectSection, SectionFlags, SectionKind, elf};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about, group(ArgGroup::new("radix").args(["decimal","octal","hex"])))]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each flag corresponds to a GNU size option"
)]
struct Args {
    #[arg(short = 'B', long, help = "Use Berkeley text, data and BSS columns")]
    berkeley: bool,
    #[arg(short, long, help = "Print the total of all input files")]
    totals: bool,
    #[arg(short, long, help = "Show sizes in decimal")]
    decimal: bool,
    #[arg(short, long, help = "Show sizes in octal")]
    octal: bool,
    #[arg(short = 'x', long, help = "Show sizes in hexadecimal")]
    hex: bool,
    #[arg(
        value_name = "FILE",
        default_value = "a.out",
        help = "ELF executables, shared objects or relocatable objects"
    )]
    files: Vec<PathBuf>,
}

#[derive(Default)]
struct Sizes {
    text: u64,
    data: u64,
    bss: u64,
}

fn add(sum: &mut u64, value: u64) -> io::Result<()> {
    *sum = sum
        .checked_add(value)
        .ok_or_else(|| io::Error::other("ELF section size overflow"))?;
    Ok(())
}

fn measure(path: &Path) -> io::Result<Sizes> {
    let buf = fs::read(path)?;
    let file = object::File::parse(buf.as_slice()).map_err(io::Error::other)?;
    let mut result = Sizes::default();
    for sec in file.sections() {
        let SectionFlags::Elf { sh_flags } = sec.flags() else {
            return Err(io::Error::other("expected ELF section flags"));
        };
        if sh_flags & u64::from(elf::SHF_ALLOC) == 0 {
            continue;
        }
        let dest = if matches!(
            sec.kind(),
            SectionKind::UninitializedData | SectionKind::UninitializedTls
        ) {
            &mut result.bss
        } else if sh_flags & u64::from(elf::SHF_WRITE) != 0 {
            &mut result.data
        } else {
            &mut result.text
        };
        add(dest, sec.size())?;
    }
    Ok(result)
}

fn print(out: &mut impl Write, args: &Args, sizes: &Sizes, filename: &[u8]) -> io::Result<()> {
    let format = |n| {
        if args.hex {
            format!("{n:#x}")
        } else if args.octal && n != 0 {
            format!("0{n:o}")
        } else {
            format!("{n}")
        }
    };
    let mut total = sizes.text;
    add(&mut total, sizes.data)?;
    add(&mut total, sizes.bss)?;
    let major = if args.octal {
        format!("{total:o}")
    } else {
        total.to_string()
    };
    write!(
        out,
        "{:>7}\t{:>7}\t{:>7}\t{major:>7}\t{total:>7x}\t",
        format(sizes.text),
        format(sizes.data),
        format(sizes.bss)
    )?;
    out.write_all(filename)?;
    out.write_all(b"\n")
}

fn run(args: &Args) -> io::Result<bool> {
    let mut ok = true;
    let mut printed = false;
    let mut sum = Sizes::default();
    let mut out = io::BufWriter::new(io::stdout().lock());
    for path in &args.files {
        match measure(path) {
            Ok(sizes) => {
                if !printed {
                    writeln!(
                        out,
                        "   text\t   data\t    bss\t    {}\t    hex\tfilename",
                        if args.octal { "oct" } else { "dec" }
                    )?;
                    printed = true;
                }
                add(&mut sum.text, sizes.text)?;
                add(&mut sum.data, sizes.data)?;
                add(&mut sum.bss, sizes.bss)?;
                print(&mut out, args, &sizes, path.as_os_str().as_encoded_bytes())?;
            }
            Err(error) => {
                eprintln!("size: {}: {error}", path.display());
                ok = false;
            }
        }
    }
    if args.totals && printed {
        print(&mut out, args, &sum, b"(TOTALS)")?;
    }
    out.flush()?;
    Ok(ok)
}

fn main() -> ExitCode {
    Args::run(|| match run(&Args::parse()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("size: {error}");
            ExitCode::FAILURE
        }
    })
}
