mod lines;
use clap::Parser;
use cli_schema::Schema;
use object::{Object, ObjectKind, ObjectSection, ObjectSymbol, SymbolKind};
use std::{
    fs,
    io::{self, BufRead, Write},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'e',
        long = "exe",
        default_value = "a.out",
        value_name = "ELF",
        help = "Read this linked ELF executable or shared object"
    )]
    file: PathBuf,
    #[arg(
        short = 'a',
        long,
        help = "Print each hexadecimal input address before its location"
    )]
    addresses: bool,
    #[arg(
        short = 's',
        long,
        help = "Print only the last component of a source path"
    )]
    basenames: bool,
    #[arg(
        short = 'f',
        long,
        help = "Print the enclosing ELF function symbol before its location"
    )]
    functions: bool,
    #[arg(
        short = 'j',
        long,
        value_name = "SECTION",
        help = "Interpret addresses as offsets from this section"
    )]
    section: Option<String>,
    #[arg(
        value_name = "ADDRESS",
        help = "Hexadecimal addresses, or use stdin when omitted"
    )]
    probes: Vec<String>,
}

struct Function<'a> {
    start: u64,
    end: u64,
    name: &'a [u8],
}
struct Lookup<'a> {
    rows: Vec<lines::Line>,
    functions: Vec<Function<'a>>,
    width: usize,
    section: Option<(u64, u64)>,
}

impl Lookup<'_> {
    fn print(&self, value: &str, args: &Args, out: &mut impl Write) -> io::Result<()> {
        let raw = value.trim();
        let address = u64::from_str_radix(
            raw.strip_prefix("0x")
                .or_else(|| raw.strip_prefix("0X"))
                .unwrap_or(raw),
            16,
        )
        .ok();
        if args.addresses {
            writeln!(
                out,
                "0x{:0width$x}",
                address.unwrap_or(0),
                width = self.width
            )?;
        }
        let address = address.and_then(|n| {
            self.section.map_or(Some(n), |(base, len)| {
                (n < len).then(|| base.checked_add(n)).flatten()
            })
        });
        if args.functions {
            let function = address.and_then(|n| {
                self.functions
                    .get(..self.functions.partition_point(|f| f.start <= n))?
                    .last()
                    .filter(|f| n < f.end)
            });
            out.write_all(function.map_or(b"??".as_slice(), |f| f.name))?;
            out.write_all(b"\n")?;
        }
        let row = address.and_then(|n| {
            self.rows
                .get(..self.rows.partition_point(|r| r.start <= n))?
                .last()
                .filter(|r| n < r.end)
        });
        if let Some(row) = row {
            let path = if args.basenames {
                row.file.file_name().unwrap_or(row.file.as_os_str())
            } else {
                row.file.as_os_str()
            };
            out.write_all(path.as_encoded_bytes())?;
            writeln!(out, ":{}", row.number)?;
        } else {
            out.write_all(b"??:0\n")?;
        }
        Ok(())
    }
}

fn run(args: &Args) -> io::Result<()> {
    let data = fs::read(&args.file)?;
    let file = object::File::parse(data.as_slice()).map_err(io::Error::other)?;
    if !matches!(file.kind(), ObjectKind::Executable | ObjectKind::Dynamic) {
        return Err(io::Error::other(
            "expected a linked ELF executable or shared object",
        ));
    }
    let section = args
        .section
        .as_ref()
        .map(|name| {
            file.section_by_name(name)
                .map(|s| (s.address(), s.size()))
                .ok_or_else(|| io::Error::other(format!("{name}: section not found")))
        })
        .transpose()?;
    let mut functions = Vec::new();
    if args.functions {
        for symbol in file.symbols().chain(file.dynamic_symbols()) {
            if !symbol.is_undefined() && symbol.kind() == SymbolKind::Text {
                let start = symbol.address();
                functions.push(Function {
                    start,
                    end: start.saturating_add(symbol.size()),
                    name: symbol.name_bytes().map_err(io::Error::other)?,
                });
            }
        }
        functions.sort_by_key(|f| (f.start, f.end));
    }
    let lookup = Lookup {
        rows: lines::read(&file)?,
        functions,
        width: if file.is_64() { 16 } else { 8 },
        section,
    };
    let mut out = io::BufWriter::new(io::stdout().lock());
    if args.probes.is_empty() {
        for value in io::stdin().lock().lines() {
            lookup.print(&value?, args, &mut out)?;
            out.flush()?;
        }
    } else {
        for value in &args.probes {
            lookup.print(value, args, &mut out)?;
        }
    }
    out.flush()
}

fn main() -> ExitCode {
    Args::run(|| match run(&Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("addr2line: {error}");
            ExitCode::FAILURE
        }
    })
}
