use clap::Parser;
use cli_schema::Schema;
use std::{
    fs,
    io::{self, Write},
    path::Path,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'x',
        long,
        help = "Show resident and dirty kibibytes for each mapping"
    )]
    extended: bool,
    #[arg(short = 'q', long, help = "Suppress column headings and totals")]
    quiet: bool,
    #[arg(
        short = 'p',
        long = "show-path",
        help = "Show complete paths to mapped files"
    )]
    paths: bool,
    #[arg(
        short = 'A',
        long = "range",
        value_name = "LOW,HIGH",
        help = "Limit mappings by hexadecimal address"
    )]
    range: Option<String>,
    #[arg(
        required = true,
        value_name = "PID",
        help = "One or more numeric process IDs"
    )]
    pids: Vec<u32>,
}
struct Region {
    start: u64,
    end: u64,
    mode: String,
    name: String,
    rss: u64,
    dirty: u64,
}
fn header(line: &str, paths: bool) -> Option<Region> {
    let mut fields = line.split_ascii_whitespace();
    let (start, end) = fields.next()?.split_once('-')?;
    let start = u64::from_str_radix(start, 16).ok()?;
    let end = u64::from_str_radix(end, 16).ok()?;
    let perms = fields.next()?;
    let _offset = fields.next()?;
    let _device = fields.next()?;
    let inode = fields.next()?;
    let filename = fields
        .next()
        .and_then(|word| line.find(word).and_then(|offset| line.get(offset..)))
        .unwrap_or("");
    let name = if filename == "[stack]" {
        "  [ stack ]"
    } else if inode == "0" || filename.is_empty() {
        "  [ anon ]"
    } else if paths {
        filename
    } else {
        filename.rsplit('/').next().unwrap_or(filename)
    };
    let mode = format!(
        "{}{}-",
        perms.get(..3)?,
        if perms.ends_with('s') { "s" } else { "-" }
    );
    Some(Region {
        start,
        end,
        mode,
        name: name.to_string(),
        rss: 0,
        dirty: 0,
    })
}
fn regions(text: &str, paths: bool) -> Vec<Region> {
    let mut result = Vec::new();
    for line in text.lines() {
        if let Some(region) = header(line, paths) {
            result.push(region);
            continue;
        }
        if let Some(last) = result.last_mut()
            && let Some((label, kib)) = line.split_once(':')
        {
            let value = kib
                .split_ascii_whitespace()
                .next()
                .and_then(|n| n.parse().ok())
                .unwrap_or_default();
            match label {
                "Rss" => last.rss = value,
                "Shared_Dirty" | "Private_Dirty" => last.dirty = last.dirty.saturating_add(value),
                _ => {}
            }
        }
    }
    result
}
fn address_range(arg: Option<&str>) -> Option<(u64, u64)> {
    fn hex(s: &str, default: u64) -> Option<u64> {
        if s.is_empty() {
            Some(default)
        } else {
            u64::from_str_radix(s.trim_start_matches("0x"), 16).ok()
        }
    }
    let (lo, hi) = arg.unwrap_or(",").split_once(',')?;
    Some((hex(lo, 0)?, hex(hi, u64::MAX)?))
}
fn report(
    out: &mut impl Write,
    root: &Path,
    pid: u32,
    args: &Args,
    bounds: (u64, u64),
) -> io::Result<()> {
    let dir = root.join("proc").join(pid.to_string());
    let command = fs::read(dir.join("cmdline"))?;
    let data = fs::read_to_string(dir.join(if args.extended { "smaps" } else { "maps" }))?;
    write!(out, "{pid}:   ")?;
    let text = command.strip_suffix(b"\0").unwrap_or(&command);
    if text.is_empty() {
        let name = fs::read_to_string(dir.join("comm"))?;
        write!(out, "[{}]", name.trim_end())?;
    } else {
        out.write_all(&text.split(|b| *b == 0).collect::<Vec<_>>().join(&b' '))?;
    }
    writeln!(out)?;
    if args.extended && !args.quiet {
        writeln!(
            out,
            "Address           Kbytes     RSS   Dirty Mode  Mapping"
        )?;
    }
    let (mut total, mut resident, mut dirty) = (0u64, 0u64, 0u64);
    for r in regions(&data, args.paths) {
        if r.end <= bounds.0 || r.start > bounds.1 {
            continue;
        }
        let kib = r.end.saturating_sub(r.start) / 1024;
        total = total.saturating_add(kib);
        resident = resident.saturating_add(r.rss);
        dirty = dirty.saturating_add(r.dirty);
        if args.extended {
            writeln!(
                out,
                "{:016x} {kib:>7} {:>7} {:>7} {} {}",
                r.start, r.rss, r.dirty, r.mode, r.name
            )?;
        } else {
            writeln!(out, "{:016x} {kib:>6}K {} {}", r.start, r.mode, r.name)?;
        }
    }
    if !args.quiet {
        if args.extended {
            writeln!(out, "---------------- ------- ------- ------- ")?;
            writeln!(out, "total kB         {total:>7} {resident:>7} {dirty:>7}")?;
        } else {
            writeln!(out, " total          {total:>7}K")?;
        }
    }
    Ok(())
}
fn run(args: &Args) -> io::Result<ExitCode> {
    let Some(bounds) = address_range(args.range.as_deref()) else {
        eprintln!("pmap: invalid address range");
        return Ok(ExitCode::FAILURE);
    };
    let mut out = io::stdout().lock();
    let mut status = ExitCode::SUCCESS;
    for &pid in &args.pids {
        if let Err(e) = report(&mut out, &cli_proc::root(), pid, args, bounds) {
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied
            ) {
                status = ExitCode::from(42);
            } else {
                return Err(e);
            }
        }
    }
    Ok(status)
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| run(&Args::parse()))
}
