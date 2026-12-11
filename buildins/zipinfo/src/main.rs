mod central;

use central::{Directory, Entry};
use clap::{ArgAction, ArgGroup, Parser};
use cli_schema::Schema;
use glob::{MatchOptions, Pattern};
use std::{
    fs::File,
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about, disable_help_flag=true, group(ArgGroup::new("format").args(["names", "names_extra", "short"])))]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Info-ZIP exposes independent presentation flags"
)]
struct Args {
    #[arg(long, action=ArgAction::Help, help="Print help")]
    help: Option<bool>,
    #[arg(short = '1', help = "Print only member names")]
    names: bool,
    #[arg(short = '2', help = "Print names and any requested header or totals")]
    names_extra: bool,
    #[arg(short, help = "Print short member details (default)")]
    short: bool,
    #[arg(short = 'h', help = "Print archive name, size and member count")]
    header: bool,
    #[arg(short, help = "Print totals for selected members")]
    totals: bool,
    #[arg(short = 'C', help = "Ignore ASCII case when matching member names")]
    ignore_case: bool,
    #[arg(value_name = "ARCHIVE", help = "ZIP file to inspect")]
    archive: PathBuf,
    #[arg(
        value_name = "PATTERN",
        help = "Select member names with shell-style wildcards"
    )]
    members: Vec<String>,
}

fn permissions(mode: u32) -> String {
    let mut text = String::from(match mode & 0o170_000 {
        0o040_000 => "d",
        0o120_000 => "l",
        0o010_000 => "p",
        0o020_000 => "c",
        0o060_000 => "b",
        0o140_000 => "s",
        _ => "-",
    });
    for (mask, c) in [
        (0o400, 'r'),
        (0o200, 'w'),
        (0o100, 'x'),
        (0o040, 'r'),
        (0o020, 'w'),
        (0o010, 'x'),
        (0o004, 'r'),
        (0o002, 'w'),
        (0o001, 'x'),
    ] {
        let ch = match (mask, mode & mask != 0) {
            (0o100, true) if mode & 0o4000 != 0 => 's',
            (0o100, false) if mode & 0o4000 != 0 => 'S',
            (0o010, true) if mode & 0o2000 != 0 => 's',
            (0o010, false) if mode & 0o2000 != 0 => 'S',
            (0o001, true) if mode & 0o1000 != 0 => 't',
            (0o001, false) if mode & 0o1000 != 0 => 'T',
            (_, true) => c,
            (_, false) => '-',
        };
        text.push(ch);
    }
    text
}

fn details(out: &mut impl Write, e: &Entry) -> io::Result<()> {
    let version = e.creator & 255;
    let system = match e.creator >> 8 {
        0 => "fat",
        3 => "unx",
        10 => "t32",
        19 => "osx",
        _ => "???",
    };
    let mut kind = if e.text { 't' } else { 'b' };
    if e.flags & 1 != 0 {
        kind = kind.to_ascii_uppercase();
    }
    let extra = match (e.extra != 0, e.flags & 8 != 0) {
        (false, false) => '-',
        (true, false) => 'x',
        (false, true) => 'l',
        (true, true) => 'X',
    };
    let method = match e.method {
        0 => "stor",
        1 => "shrk",
        8 => match (e.flags >> 1) & 3 {
            0 => "defN",
            1 => "defX",
            2 => "defF",
            _ => "defS",
        },
        9 => "d64N",
        12 => "bzip",
        14 => "lzma",
        _ => "unkn",
    };
    let months = [
        "???", "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month = months
        .get(usize::from((e.date >> 5) & 15))
        .unwrap_or(&"???");
    let year = (1980_u16.saturating_add(e.date >> 9)) % 100;
    write!(
        out,
        "{}  {}.{} {system} {:8} {kind}{extra} {method} {year:02}-{month}-{:02} {:02}:{:02} ",
        permissions(e.mode >> 16),
        version / 10,
        version % 10,
        e.size,
        e.date & 31,
        e.time >> 11,
        (e.time >> 5) & 63
    )
}

fn filename(out: &mut impl Write, name: &[u8]) -> io::Result<()> {
    for &byte in name {
        match byte {
            0..=31 => out.write_all(&[b'^', byte.saturating_add(64)])?,
            127 => out.write_all(b"^?")?,
            _ => out.write_all(&[byte])?,
        }
    }
    writeln!(out)
}

fn run(args: &Args) -> io::Result<ExitCode> {
    let mut archive = Directory::open(File::open(&args.archive)?)?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    let selected = !args.members.is_empty();
    let default = !(args.names || args.names_extra || args.totals || args.header || selected);
    let names = args.names || args.names_extra;
    let show_members = names || args.short || default || selected;
    let mut patterns = args
        .members
        .iter()
        .map(|s| Pattern::new(s).map(|p| (p, false)))
        .collect::<Result<Vec<_>, _>>()
        .map_err(io::Error::other)?;
    let options = MatchOptions {
        case_sensitive: !args.ignore_case,
        ..MatchOptions::new()
    };
    if !args.names && (default || args.header) {
        writeln!(
            out,
            "Archive:  {}\nZip file size: {} bytes, number of entries: {}",
            args.archive.display(),
            archive.size,
            archive.count
        )?;
    }
    let (mut count, mut size, mut compressed) = (0u64, 0u64, 0u64);
    for _ in 0..archive.count {
        let entry = archive.next()?;
        if selected {
            let name = String::from_utf8_lossy(&entry.name);
            let mut include = false;
            for (pattern, matched) in &mut patterns {
                if pattern.matches_with(&name, options) {
                    *matched = true;
                    include = true;
                }
            }
            if !include {
                continue;
            }
        }
        count = count.saturating_add(1);
        size = size.saturating_add(u64::from(entry.size));
        compressed = compressed.saturating_add(u64::from(entry.compressed));
        if show_members {
            if !names {
                details(&mut out, &entry)?;
            }
            filename(&mut out, &entry.name)?;
        }
    }
    if !args.names && (default || args.totals) {
        let delta = i128::from(size).saturating_sub(i128::from(compressed));
        let tenth = delta
            .saturating_mul(1000)
            .saturating_add(delta.signum().saturating_mul(i128::from(size) / 2))
            .checked_div(i128::from(size))
            .unwrap_or_default();
        let singular = if count == 1 { "file" } else { "files" };
        let sign = if tenth < 0 { "-" } else { "" };
        writeln!(
            out,
            "{count} {singular}, {size} bytes uncompressed, {compressed} bytes compressed:  {sign}{}.{}%",
            tenth.unsigned_abs() / 10,
            tenth.unsigned_abs() % 10
        )?;
    }
    out.flush()?;
    let mut status = ExitCode::SUCCESS;
    for (pattern, matched) in patterns {
        if !matched {
            eprintln!("caution: filename not matched:  {pattern}");
            status = ExitCode::from(11);
        }
    }
    Ok(status)
}

fn parse() -> Args {
    let mut args = std::env::args_os();
    let _ = args.next();
    if args.len() == 1 && args.next().is_some_and(|value| value == "-h") {
        Args::parse_from(["zipinfo", "--help"])
    } else {
        Args::parse()
    }
}

fn main() -> ExitCode {
    Args::run(|| match run(&parse()) {
        Ok(status) => status,
        Err(error) => {
            eprintln!("zipinfo: {error}");
            ExitCode::FAILURE
        }
    })
}
