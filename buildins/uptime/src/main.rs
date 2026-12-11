use chrono::{Local, TimeZone};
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
        short = 'p',
        long,
        conflicts_with = "since",
        help = "Describe elapsed uptime using whole minutes"
    )]
    pretty: bool,
    #[arg(short = 's', long, help = "Print the local boot date and time")]
    since: bool,
}

fn pretty(minutes: u64) -> String {
    let mut remaining = minutes;
    let mut parts = Vec::new();
    for (span, unit) in [
        (525_600, "year"),
        (10_080, "week"),
        (1_440, "day"),
        (60, "hour"),
        (1, "minute"),
    ] {
        let n = remaining.checked_div(span).unwrap_or(0);
        remaining = remaining.checked_rem(span).unwrap_or(0);
        if n != 0 {
            parts.push(format!("{n} {unit}{}", if n == 1 { "" } else { "s" }));
        }
    }
    if parts.is_empty() {
        "up 0 minutes".to_owned()
    } else {
        format!("up {}", parts.join(", "))
    }
}

fn clock_duration(minutes: u64) -> String {
    let days = minutes / 1440;
    let hours = (minutes / 60) % 24;
    let mins = minutes % 60;
    let prefix = match days {
        0 => String::new(),
        1 => "1 day, ".to_owned(),
        n => format!("{n} days, "),
    };
    if hours == 0 {
        format!("{prefix}{mins} min")
    } else {
        format!("{prefix}{hours:>2}:{mins:02}")
    }
}

fn sessions(root: &Path) -> usize {
    #[cfg(target_os = "linux")]
    let width = std::mem::size_of::<libc::utmpx>();
    #[cfg(not(target_os = "linux"))]
    let width = 384;
    let Ok(bytes) =
        fs::read(root.join("run/utmp")).or_else(|_| fs::read(root.join("var/run/utmp")))
    else {
        return 0;
    };
    bytes
        .chunks_exact(width)
        .filter(|entry| {
            entry
                .get(..2)
                .and_then(|v| v.try_into().ok())
                .is_some_and(|value| i16::from_ne_bytes(value) == 7)
        })
        .count()
}

fn run(args: &Args) -> io::Result<()> {
    let root = cli_proc::root();
    let mut out = io::stdout().lock();
    if args.since {
        let stat = cli_proc::read(&root, "stat")?;
        let time = stat
            .lines()
            .find_map(|s| s.strip_prefix("btime "))
            .and_then(|s| s.parse::<i64>().ok())
            .and_then(|v| Local.timestamp_opt(v, 0).single())
            .ok_or_else(|| io::Error::other("missing or invalid boot time"))?;
        return writeln!(out, "{}", time.format("%Y-%m-%d %H:%M:%S"));
    }
    let text = cli_proc::read(&root, "uptime")?;
    let seconds = text
        .split_ascii_whitespace()
        .next()
        .and_then(|s| s.split('.').next())
        .and_then(|v| v.parse::<u64>().ok())
        .ok_or_else(|| io::Error::other("invalid uptime"))?;
    let minutes = seconds / 60;
    if args.pretty {
        return writeln!(out, "{}", pretty(minutes));
    }
    let load = cli_proc::read(&root, "loadavg")?;
    let values = load.split_ascii_whitespace().take(3).collect::<Vec<_>>();
    if values.len() != 3 {
        return Err(io::Error::other("invalid load averages"));
    }
    let users = sessions(&root);
    writeln!(
        out,
        " {} up {}, {users:>2} user{},  load average: {}",
        Local::now().format("%H:%M:%S"),
        clock_duration(minutes),
        if users > 1 { "s" } else { "" },
        values.join(", ")
    )
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| run(&Args::parse()).map(|()| ExitCode::SUCCESS))
}
