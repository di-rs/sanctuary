use clap::Parser;
use cli_proc::Process;
use cli_schema::Schema;
use nix::unistd::{SysconfVar, Uid, sysconf};
use std::{
    ffi::OsString,
    fs,
    io::{self, Write},
    os::unix::ffi::OsStrExt,
    path::Path,
    process::{self, ExitCode},
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'e',
        short_alias = 'A',
        long = "everyone",
        help = "Select every Linux process"
    )]
    all: bool,
    #[arg(
        short = 'p',
        long = "pid",
        value_delimiter = ',',
        help = "Select comma-separated process IDs"
    )]
    pids: Vec<u32>,
    #[arg(
        long = "ppid",
        value_delimiter = ',',
        help = "Select children of these process IDs"
    )]
    parents: Vec<u32>,
    #[arg(
        short = 'C',
        value_delimiter = ',',
        help = "Select processes by executable name"
    )]
    commands: Vec<OsString>,
    #[arg(
        short = 'o',
        long = "format",
        value_delimiter = ',',
        help = "Select columns, with optional =HEADING overrides"
    )]
    format: Vec<String>,
    #[arg(
        long = "no-headers",
        visible_alias = "no-heading",
        help = "Omit the column headings"
    )]
    no_headers: bool,
}

#[derive(Clone, Copy)]
enum Field {
    Pid,
    Parent,
    Group,
    Session,
    State,
    Nice,
    Name,
    Args,
    Tty,
    Time,
}
struct Column {
    field: Field,
    heading: String,
    width: usize,
    left: bool,
}

fn column(spec: &str, pid_width: usize) -> Result<Column, String> {
    let (name, label) = spec
        .split_once('=')
        .map_or((spec, None), |(n, l)| (n, Some(l)));
    let (field, heading, width, left) = match name.trim() {
        "pid" | "tgid" => (Field::Pid, "PID", pid_width, false),
        "ppid" => (Field::Parent, "PPID", pid_width, false),
        "pgid" | "pgrp" => (Field::Group, "PGID", pid_width, false),
        "sid" | "sess" | "session" => (Field::Session, "SID", pid_width, false),
        "state" | "s" => (Field::State, "S", 1, false),
        "nice" | "ni" => (Field::Nice, "NI", 3, false),
        "comm" | "ucmd" | "ucomm" => (Field::Name, "COMMAND", 15, true),
        "args" | "cmd" | "command" => (Field::Args, "COMMAND", 27, true),
        "tty" | "tt" | "tname" => (Field::Tty, "TT", 8, true),
        "time" | "cputime" => (Field::Time, "TIME", 8, false),
        unknown => return Err(format!("unknown output column '{unknown}'")),
    };
    let heading = label.unwrap_or(heading).to_owned();
    Ok(Column {
        field,
        width: width.max(heading.len()),
        heading,
        left,
    })
}

fn tty_name(tty: u32) -> String {
    let major = (tty >> 8) & 0xfff;
    let minor = (tty & 0xff) | ((tty >> 12) & 0xfff00);
    match (major, minor) {
        (0, 0) => String::from("?"),
        (136..=143, n) => format!("pts/{}", ((major & 7) << 8).saturating_add(n)),
        (4, 0..64) => format!("tty{minor}"),
        (4, n) => format!("ttyS{}", n.saturating_sub(64)),
        (5, 1) => String::from("console"),
        (204, 64..128) => format!("ttyAMA{}", minor.saturating_sub(64)),
        _ => format!("{major}:{minor}"),
    }
}
fn render(field: Field, p: &Process, ticks: u64) -> Vec<u8> {
    match field {
        Field::Pid => p.pid.to_string(),
        Field::Parent => p.parent.to_string(),
        Field::Group => p.group.to_string(),
        Field::Session => p.session.to_string(),
        Field::Nice => p.nice.to_string(),
        Field::State => return vec![p.state],
        Field::Name => return p.name.as_bytes().to_vec(),
        Field::Args => {
            if p.arguments.is_empty() {
                let mut name = vec![b'['];
                name.extend(p.name.as_bytes());
                name.push(b']');
                return name;
            }
            return p
                .arguments
                .iter()
                .map(|s| s.as_bytes())
                .collect::<Vec<_>>()
                .join(&b' ');
        }
        Field::Tty => tty_name(p.tty),
        Field::Time => {
            let seconds = p.cpu_ticks.checked_div(ticks).unwrap_or_default();
            format!(
                "{:02}:{:02}:{:02}",
                seconds / 3600,
                (seconds / 60) % 60,
                seconds % 60
            )
        }
    }
    .into_bytes()
}
fn row(out: &mut impl Write, cols: &[Column], values: &[Vec<u8>]) -> io::Result<()> {
    for (index, (col, value)) in cols.iter().zip(values).enumerate() {
        if index > 0 {
            out.write_all(b" ")?;
        }
        let padding = col.width.saturating_sub(value.len());
        if !col.left {
            write!(out, "{:padding$}", "")?;
        }
        out.write_all(value)?;
        if col.left && index.saturating_add(1) < cols.len() {
            write!(out, "{:padding$}", "")?;
        }
    }
    writeln!(out)
}
fn uid(root: &Path, pid: u32) -> Option<u32> {
    let status = fs::read_to_string(root.join(format!("proc/{pid}/status"))).ok()?;
    status
        .lines()
        .find_map(|line| line.strip_prefix("Uid:"))?
        .split_ascii_whitespace()
        .nth(1)?
        .parse()
        .ok()
}
fn run(args: &Args) -> Result<ExitCode, String> {
    let root = cli_proc::root();
    let default = ["pid", "tty=TTY", "time", "comm=CMD"];
    let specs = if args.format.is_empty() {
        default.into_iter().collect()
    } else {
        args.format.iter().map(String::as_str).collect::<Vec<_>>()
    };
    let pid_width =
        cli_proc::read(&root, "sys/kernel/pid_max").map_or(5, |s| s.trim().len().max(5));
    let cols = specs
        .into_iter()
        .map(|spec| column(spec, pid_width))
        .collect::<Result<Vec<_>, _>>()?;
    let processes = cli_proc::processes(&root).map_err(|e| e.to_string())?;
    let tty = processes
        .iter()
        .find(|p| p.pid == process::id())
        .map_or(0, |p| p.tty);
    let ticks = sysconf(SysconfVar::CLK_TCK)
        .ok()
        .flatten()
        .and_then(|n| u64::try_from(n).ok())
        .filter(|&n| n > 0)
        .unwrap_or(100);
    let default_select =
        !args.all && args.parents.is_empty() && args.pids.is_empty() && args.commands.is_empty();
    let mut out = io::stdout().lock();
    if !args.no_headers && cols.iter().any(|c| !c.heading.is_empty()) {
        let header = cols
            .iter()
            .map(|c| c.heading.as_bytes().to_vec())
            .collect::<Vec<_>>();
        row(&mut out, &cols, &header).map_err(|e| e.to_string())?;
    }
    let mut found = false;
    for p in processes {
        if args.all
            || args.pids.contains(&p.pid)
            || args.parents.contains(&p.parent)
            || args.commands.contains(&p.name)
            || (default_select
                && tty == p.tty
                && uid(&root, p.pid) == Some(Uid::effective().as_raw()))
        {
            let values = cols
                .iter()
                .map(|c| render(c.field, &p, ticks))
                .collect::<Vec<_>>();
            row(&mut out, &cols, &values).map_err(|e| e.to_string())?;
            found = true;
        }
    }
    Ok(if found {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
fn main() -> ExitCode {
    Args::run(|| {
        run(&Args::parse()).unwrap_or_else(|err| {
            eprintln!("ps: {err}");
            ExitCode::FAILURE
        })
    })
}
