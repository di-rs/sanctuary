use clap::Parser;
use cli_schema::Schema;
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'o',
        long,
        value_delimiter = ',',
        default_value = "COMMAND,PID,TYPE,SIZE,MODE,M,START,END,PATH",
        help = "Choose columns"
    )]
    output: Vec<String>,
    #[arg(short = 'n', long, help = "Omit heading row")]
    noheadings: bool,
    #[arg(short = 'r', long, help = "Use unaligned output")]
    raw: bool,
    #[arg(short = 'b', long, help = "Print exact file sizes")]
    bytes: bool,
    #[arg(short = 'p', long, help = "Only show locks for this PID")]
    pid: Option<i32>,
}
struct Lock<'a> {
    kind: &'a str,
    mode: &'a str,
    mandatory: bool,
    pid: i32,
    major: u64,
    minor: u64,
    inode: u64,
    start: u64,
    end: u64,
    waiting: bool,
}
impl<'a> Lock<'a> {
    fn parse(line: &'a str) -> Option<Self> {
        let mut words = line.split_ascii_whitespace();
        words.next()?;
        let mut kind = words.next()?;
        let waiting = kind == "->";
        if waiting {
            kind = words.next()?;
        }
        let mandatory = words.next()? == "MANDATORY";
        let mode = words.next()?;
        let pid = words.next()?.parse().ok()?;
        let mut dev = words.next()?.split(':');
        let major = u64::from_str_radix(dev.next()?, 16).ok()?;
        let minor = u64::from_str_radix(dev.next()?, 16).ok()?;
        let inode = dev.next()?.parse().ok()?;
        let start = words.next()?.parse().ok()?;
        let tail = words.next()?;
        let end = if tail == "EOF" { 0 } else { tail.parse().ok()? };
        Some(Self {
            kind,
            mode,
            mandatory,
            pid,
            major,
            minor,
            inode,
            start,
            end,
            waiting,
        })
    }
    fn file(&self, root: &Path) -> Option<(u64, PathBuf)> {
        let entries = fs::read_dir(root.join("proc").join(self.pid.to_string()).join("fd")).ok()?;
        for entry in entries.flatten() {
            let Ok(meta) = fs::metadata(entry.path()) else {
                continue;
            };
            let dev = meta.dev();
            let major = ((dev >> 8) & 0xfff) | ((dev >> 32) & !0xfff);
            let minor = (dev & 255) | ((dev >> 12) & !255);
            if (self.major, self.minor, self.inode) == (major, minor, meta.ino())
                && let Ok(path) = fs::read_link(entry.path())
            {
                return Some((meta.len(), path));
            }
        }
        None
    }
}
fn cell(
    column: &str,
    lock: &Lock<'_>,
    command: &str,
    file: Option<&(u64, PathBuf)>,
    bytes: bool,
) -> String {
    match column {
        "COMMAND" => command.to_owned(),
        "PID" => lock.pid.to_string(),
        "TYPE" => lock.kind.into(),
        "SIZE" => file.map_or_else(String::new, |(len, _)| cli_sysfs::size(*len, bytes)),
        "MODE" => format!("{}{}", lock.mode, if lock.waiting { "*" } else { "" }),
        "M" => u8::from(lock.mandatory).to_string(),
        "START" => lock.start.to_string(),
        "END" => lock.end.to_string(),
        "PATH" => file.map_or_else(String::new, |(_, p)| p.display().to_string()),
        "INODE" => lock.inode.to_string(),
        "MAJ:MIN" => format!("{}:{}", lock.major, lock.minor),
        _ => String::new(),
    }
}
fn run(args: &Args) -> io::Result<()> {
    let root = cli_proc::root();
    let text = cli_proc::read(&root, "locks")?;
    let columns = args
        .output
        .iter()
        .map(|c| c.to_ascii_uppercase())
        .collect::<Vec<_>>();
    let numeric: Vec<_> = columns
        .iter()
        .map(|c| matches!(c.as_str(), "PID" | "SIZE" | "M" | "START" | "END" | "INODE"))
        .collect();
    if columns.iter().any(|c| {
        !matches!(
            c.as_str(),
            "COMMAND"
                | "PID"
                | "TYPE"
                | "SIZE"
                | "MODE"
                | "M"
                | "START"
                | "END"
                | "PATH"
                | "INODE"
                | "MAJ:MIN"
        )
    }) {
        return Err(io::Error::other("unsupported output column"));
    }
    let need_file = columns
        .iter()
        .any(|c| matches!(c.as_str(), "SIZE" | "PATH"));
    let mut rows = Vec::new();
    for lock in text
        .lines()
        .rev()
        .filter_map(Lock::parse)
        .filter(|l| args.pid.is_none_or(|p| l.pid == p))
    {
        let command = if columns.iter().any(|s| s == "COMMAND") {
            fs::read_to_string(root.join(format!("proc/{}/comm", lock.pid))).unwrap_or_default()
        } else {
            String::new()
        };
        let file = need_file.then(|| lock.file(&root)).flatten();
        let row = columns
            .iter()
            .zip(&numeric)
            .map(|(c, &right)| {
                let v = cell(c, &lock, command.trim_end(), file.as_ref(), args.bytes);
                if !args.raw && args.noheadings && right {
                    format!("{v:>width$}", width = c.len())
                } else {
                    v
                }
            })
            .collect();
        rows.push(row);
    }
    if rows.is_empty() {
        return Ok(());
    }
    let mut out = io::stdout().lock();
    cli_sysfs::table(
        &mut out,
        &columns,
        &rows,
        &numeric,
        args.raw,
        !args.noheadings,
    )?;
    out.flush()
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| run(&Args::parse()).map(|()| ExitCode::SUCCESS))
}
