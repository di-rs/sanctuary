use chrono::{DateTime, Local, Utc};
use clap::{Parser, ValueEnum};
use cli_schema::Schema;
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Clone, Copy, ValueEnum, PartialEq, Eq)]
enum Time {
    Short,
    Full,
    Iso,
    Notime,
}
#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'f',
        long,
        default_value = "/var/log/wtmp",
        help = "Read this login history file"
    )]
    file: PathBuf,
    #[arg(short = 'n', long = "limit", help = "Maximum number of matching rows")]
    limit: Option<usize>,
    #[arg(short = 'R', long, help = "Hide the remote host column")]
    nohostname: bool,
    #[arg(short = 'w', long, help = "Show complete user and host names")]
    fullnames: bool,
    #[arg(short = 'F', long, help = "Show full login and logout timestamps")]
    fulltimes: bool,
    #[arg(
        long,
        value_enum,
        default_value = "short",
        help = "Select short, full, ISO or no timestamps"
    )]
    time_format: Time,
    #[arg(
        value_name = "USER|TTY",
        help = "Only show matching users or terminals"
    )]
    filters: Vec<String>,
}
struct Entry {
    kind: i16,
    terminal: String,
    user: String,
    host: String,
    stamp: i64,
}
#[derive(Copy, Clone)]
enum End {
    Logout(i64),
    Down(i64),
    Crash(i64),
}
impl End {
    const fn time(self) -> i64 {
        match self {
            Self::Logout(t) | Self::Down(t) | Self::Crash(t) => t,
        }
    }
}
fn datetime(seconds: i64) -> io::Result<DateTime<Local>> {
    DateTime::<Utc>::from_timestamp(seconds, 0)
        .map(|date| date.with_timezone(&Local))
        .ok_or_else(|| io::Error::other("timestamp outside supported range"))
}
fn formatted(stamp: i64, style: Time, logout: bool) -> io::Result<String> {
    let pattern = match (style, logout) {
        (Time::Iso, _) => "%Y-%m-%dT%H:%M:%S%:z",
        (Time::Full, _) => "%a %b %e %H:%M:%S %Y",
        (Time::Short, true) => "%H:%M",
        (Time::Short, false) => "%a %b %e %H:%M",
        (Time::Notime, _) => return Ok(String::new()),
    };
    Ok(datetime(stamp)?.format(pattern).to_string())
}
fn duration(seconds: i64) -> String {
    let minutes = seconds.max(0) / 60;
    let days = minutes / 1440;
    let hours = (minutes % 1440) / 60;
    let remainder = minutes % 60;
    if days > 0 {
        format!("({days}+{hours:02}:{remainder:02})")
    } else {
        format!("({hours:02}:{remainder:02})")
    }
}
fn row(
    r: &Entry,
    terminal: &str,
    end: Option<End>,
    style: Time,
    args: &Args,
    out: &mut impl Write,
) -> io::Result<()> {
    let field = |value: &str, width| {
        if args.fullnames {
            value.to_owned()
        } else {
            value.chars().take(width).collect()
        }
    };
    write!(out, "{:<8} {:<12} ", field(&r.user, 8), field(terminal, 12))?;
    if !args.nohostname {
        write!(out, "{:<16} ", field(&r.host, 16))?;
    }
    write!(out, "{} ", formatted(r.stamp, style, false)?)?;
    if let Some(e) = end {
        if style != Time::Notime {
            let text = match e {
                End::Logout(t) => formatted(t, style, true)?,
                End::Down(_) => "down".to_owned(),
                End::Crash(_) => "crash".to_owned(),
            };
            let width = match style {
                Time::Full => 24,
                Time::Iso => 25,
                _ => 5,
            };
            write!(out, "- {text:<width$}")?;
        }
        writeln!(out, "  {}", duration(e.time().saturating_sub(r.stamp)))
    } else {
        let mut active = false;
        cli_utmp::visit(None, |entry| {
            active |= entry.terminal == r.terminal.as_bytes()
                && entry.user == r.user.as_bytes()
                && entry.timestamp == r.stamp;
            Ok(())
        })?;
        let status = if r.kind == 2 {
            "  still running"
        } else {
            match (active, style) {
                (true, Time::Notime) => " logged in",
                (true, _) => "  still logged in",
                (false, Time::Notime) => " no logout",
                (false, Time::Short) => "   gone - no logout",
                (false, _) => "  gone - no logout",
            }
        };
        writeln!(out, "{status}")
    }
}
fn history(path: &Path) -> io::Result<Vec<Entry>> {
    let mut records = Vec::new();
    cli_utmp::records(Some(path), |r| {
        records.push(Entry {
            kind: r.kind,
            terminal: String::from_utf8_lossy(r.terminal).into_owned(),
            user: String::from_utf8_lossy(r.user).into_owned(),
            host: String::from_utf8_lossy(r.host).into_owned(),
            stamp: r.timestamp,
        });
        Ok(())
    })?;
    Ok(records)
}
fn run(args: &Args, out: &mut impl Write) -> io::Result<()> {
    let records = history(&args.file)?;
    let style = if args.fulltimes {
        Time::Full
    } else {
        args.time_format
    };
    let mut endings = BTreeMap::new();
    let mut boundary = None;
    let mut printed = 0usize;
    for r in records.iter().rev() {
        if r.terminal == "~" && r.user == "shutdown" {
            endings.clear();
            boundary = Some(End::Down(r.stamp));
            continue;
        }
        if r.kind == 8 {
            endings.insert(r.terminal.as_str(), End::Logout(r.stamp));
            continue;
        }
        let (tty, end) = if r.kind == 2 && r.user == "reboot" {
            let end = boundary.map(|e| End::Logout(e.time()));
            endings.clear();
            boundary = Some(End::Crash(r.stamp));
            ("system boot", end)
        } else if r.kind == 7 && !r.user.is_empty() {
            let end = endings
                .insert(r.terminal.as_str(), End::Logout(r.stamp))
                .or(boundary);
            (r.terminal.as_str(), end)
        } else {
            continue;
        };
        if !args.filters.is_empty() && !args.filters.iter().any(|s| s == &r.user || s == tty) {
            continue;
        }
        if args.limit.is_some_and(|n| printed >= n) {
            break;
        }
        row(r, tty, end, style, args, out)?;
        printed = printed.saturating_add(1);
    }
    if style != Time::Notime {
        let first = if let Some(record) = records.first() {
            record.stamp
        } else {
            let time: DateTime<Utc> = fs::metadata(&args.file)?.modified()?.into();
            time.timestamp()
        };
        let footer = if style == Time::Iso {
            Time::Iso
        } else {
            Time::Full
        };
        writeln!(
            out,
            "\n{} begins {}",
            args.file.file_name().unwrap_or_default().display(),
            formatted(first, footer, false)?
        )?;
    }
    Ok(())
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let mut out = io::BufWriter::new(io::stdout().lock());
        let result = run(&Args::parse(), &mut out);
        out.flush()?;
        Ok(result.map_or_else(
            |e| {
                eprintln!("last: {e}");
                ExitCode::FAILURE
            },
            |()| ExitCode::SUCCESS,
        ))
    })
}
