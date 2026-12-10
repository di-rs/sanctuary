use clap::{Parser, ValueEnum};
use cli_schema::Schema;
use nix::unistd::{SysconfVar, sysconf};
use std::{
    collections::HashMap,
    io::{self, Write},
    num::NonZeroU64,
    path::Path,
    thread,
    time::Duration,
};

#[derive(Clone, Copy, ValueEnum)]
enum Unit {
    #[value(name = "k")]
    Kilobyte,
    #[value(name = "K")]
    Kibibyte,
    #[value(name = "m")]
    Megabyte,
    #[value(name = "M")]
    Mebibyte,
}
impl Unit {
    const fn scale(self, kib: u64) -> u64 {
        match self {
            Self::Kilobyte => kib.saturating_mul(1024) / 1000,
            Self::Kibibyte => kib,
            Self::Megabyte => kib.saturating_mul(1024) / 1_000_000,
            Self::Mebibyte => kib / 1024,
        }
    }
    const fn name(self) -> char {
        match self {
            Self::Kilobyte => 'k',
            Self::Kibibyte => 'K',
            Self::Megabyte => 'm',
            Self::Mebibyte => 'M',
        }
    }
}
#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[command(flatten)]
    report: Report,
    #[arg(short = 'a', long, help = "Show active and inactive memory")]
    active: bool,
    #[arg(
        short = 'w',
        long,
        help = "Use the wide table, including guest CPU time"
    )]
    wide: bool,
    #[arg(
        short = 'S',
        long = "unit",
        value_enum,
        default_value = "K",
        help = "Memory units: k, K, m or M"
    )]
    unit: Unit,
    #[arg(value_name = "DELAY", help = "Seconds between reports")]
    delay: Option<NonZeroU64>,
    #[arg(
        value_name = "COUNT",
        requires = "delay",
        help = "Number of reports to write"
    )]
    count: Option<NonZeroU64>,
}
type Counters = HashMap<String, u64>;
fn counters(text: &str) -> Counters {
    text.lines()
        .filter_map(|line| {
            let mut words = line.split_ascii_whitespace();
            Some((
                words.next()?.trim_end_matches(':').to_owned(),
                words.next()?.parse().ok()?,
            ))
        })
        .collect()
}
fn get(data: &Counters, key: &str) -> u64 {
    data.get(key).copied().unwrap_or_default()
}
#[derive(Default)]
struct Snapshot {
    mem: Counters,
    vm: Counters,
    stat: Counters,
    cpu: [u64; 10],
}
fn snapshot(root: &Path) -> io::Result<Snapshot> {
    let stat = cli_proc::read(root, "stat")?;
    let mut cpu = [0; 10];
    let line = stat
        .lines()
        .find_map(|s| s.strip_prefix("cpu "))
        .ok_or_else(|| io::Error::other("missing CPU counters"))?;
    for (item, value) in cpu.iter_mut().zip(line.split_ascii_whitespace()) {
        *item = value.parse().map_err(io::Error::other)?;
    }
    Ok(Snapshot {
        mem: counters(&cli_proc::read(root, "meminfo")?),
        vm: counters(&cli_proc::read(root, "vmstat")?),
        stat: counters(&stat),
        cpu,
    })
}
fn summary(out: &mut impl Write, s: &Snapshot, unit: Unit) -> io::Result<()> {
    let m = |k| get(&s.mem, k);
    for (label, num) in [
        ("total memory", m("MemTotal")),
        (
            "used memory",
            m("MemTotal").saturating_sub(m("MemAvailable")),
        ),
        ("active memory", m("Active")),
        ("inactive memory", m("Inactive")),
        ("free memory", m("MemFree")),
        ("buffer memory", m("Buffers")),
        ("swap cache", m("Cached").saturating_add(m("SReclaimable"))),
        ("total swap", m("SwapTotal")),
        ("used swap", m("SwapTotal").saturating_sub(m("SwapFree"))),
        ("free swap", m("SwapFree")),
    ] {
        writeln!(out, "{:>13} {} {label}", unit.scale(num), unit.name())?;
    }
    for (label, num) in [
        "non-nice user",
        "nice user",
        "system",
        "idle",
        "IO-wait",
        "IRQ",
        "softirq",
        "stolen",
        "non-nice guest",
        "nice guest",
    ]
    .into_iter()
    .zip(s.cpu)
    {
        writeln!(out, "{num:>13} {label} cpu ticks")?;
    }
    for (key, label) in [
        ("pgpgin", "K paged in"),
        ("pgpgout", "K paged out"),
        ("pswpin", "pages swapped in"),
        ("pswpout", "pages swapped out"),
    ] {
        writeln!(out, "{:>13} {label}", get(&s.vm, key))?;
    }
    for (key, label) in [
        ("intr", "interrupts"),
        ("ctxt", "CPU context switches"),
        ("btime", "boot time"),
        ("processes", "forks"),
    ] {
        writeln!(out, "{:>13} {label}", get(&s.stat, key))?;
    }
    Ok(())
}
fn header(out: &mut impl Write, args: &Args) -> io::Result<()> {
    let (left, right) = if args.active {
        ("inact", "active")
    } else {
        ("buff", "cache")
    };
    if args.wide {
        writeln!(
            out,
            "--procs-- -----------------------memory---------------------- ---swap-- -----io---- -system-- ----------cpu----------"
        )?;
        writeln!(
            out,
            "   r    b         swpd         free {left:>12} {right:>12}   si   so    bi    bo   in   cs  us  sy  id  wa  st  gu"
        )
    } else {
        writeln!(
            out,
            "procs -----------memory---------- ---swap-- -----io---- -system-- ------cpu-----"
        )?;
        writeln!(
            out,
            " r  b   swpd   free {left:>6} {right:>6}   si   so    bi    bo   in   cs us sy id wa st"
        )
    }
}
fn config(var: SysconfVar, default: u64) -> u64 {
    sysconf(var)
        .ok()
        .flatten()
        .and_then(|n| u64::try_from(n).ok())
        .filter(|n| *n > 0)
        .unwrap_or(default)
}
fn ratio(n: u64, scale: u64, d: u64) -> u64 {
    n.saturating_mul(scale)
        .saturating_add(d / 2)
        .checked_div(d)
        .unwrap_or_default()
}
fn row(
    out: &mut impl Write,
    s: &Snapshot,
    prev: &Snapshot,
    args: &Args,
    centiseconds: u64,
) -> io::Result<()> {
    let mut cpu = s.cpu;
    for (n, before) in cpu.iter_mut().zip(prev.cpu) {
        *n = n.saturating_sub(before);
    }
    let [
        user,
        nice,
        system,
        idle,
        wait,
        irq,
        soft,
        steal,
        guest,
        guest_nice,
    ] = cpu;
    let total = cpu
        .iter()
        .take(8)
        .fold(0u64, |sum, n| sum.saturating_add(*n));
    let percent = |n| ratio(n, 100, total);
    let guest = guest.saturating_add(guest_nice);
    let now = |key| get(&s.mem, key);
    let left = if args.active {
        now("Inactive")
    } else {
        now("Buffers")
    };
    let right = if args.active {
        now("Active")
    } else {
        now("Cached").saturating_add(now("SReclaimable"))
    };
    let (rw, mw, cw) = if args.wide { (4, 12, 3) } else { (2, 6, 2) };
    write!(
        out,
        "{:>rw$} {:>rw$}",
        get(&s.stat, "procs_running"),
        get(&s.stat, "procs_blocked")
    )?;
    for mem in [
        now("SwapTotal").saturating_sub(now("SwapFree")),
        now("MemFree"),
        left,
        right,
    ] {
        write!(out, " {:>mw$}", args.unit.scale(mem))?;
    }
    let page_kib = config(SysconfVar::PAGE_SIZE, 4096) / 1024;
    let rate = |a: u64, b: u64| ratio(a.saturating_sub(b), 100, centiseconds);
    for (key, width) in [("pswpin", 4), ("pswpout", 4), ("pgpgin", 5), ("pgpgout", 5)] {
        let mut v = rate(get(&s.vm, key), get(&prev.vm, key));
        if key.starts_with("pswp") {
            v = args.unit.scale(v.saturating_mul(page_kib));
        }
        write!(out, " {v:>width$}")?;
    }
    for key in ["intr", "ctxt"] {
        write!(out, " {:>4}", rate(get(&s.stat, key), get(&prev.stat, key)))?;
    }
    for value in [
        percent(user.saturating_add(nice).saturating_sub(guest)),
        percent(system.saturating_add(irq).saturating_add(soft)),
        if total == 0 { 100 } else { percent(idle) },
        percent(wait),
        percent(steal),
    ] {
        write!(out, " {value:>cw$}")?;
    }
    if args.wide {
        write!(out, " {:>cw$}", percent(guest))?;
    }
    writeln!(out)
}
fn run(args: &Args) -> io::Result<()> {
    let root = cli_proc::root();
    let mut out = io::stdout().lock();
    if args.report.forks {
        return writeln!(
            out,
            "{:>13} forks",
            get(&counters(&cli_proc::read(&root, "stat")?), "processes")
        );
    }
    let mut current = snapshot(&root)?;
    if args.report.stats {
        return summary(&mut out, &current, args.unit);
    }
    let uptime = cli_proc::read(&root, "uptime")?;
    let field = uptime.split_ascii_whitespace().next().unwrap_or_default();
    let (whole, fraction) = field.split_once('.').unwrap_or((field, ""));
    let fraction = match fraction.as_bytes() {
        [] => 0,
        [a] if a.is_ascii_digit() => u64::from(a.saturating_sub(b'0')).saturating_mul(10),
        [a, b, ..] if fraction.bytes().all(|n| n.is_ascii_digit()) => {
            u64::from(a.saturating_sub(b'0'))
                .saturating_mul(10)
                .saturating_add(u64::from(b.saturating_sub(b'0')))
        }
        _ => return Err(io::Error::other("invalid proc uptime")),
    };
    let elapsed = whole
        .parse::<u64>()
        .map_err(io::Error::other)?
        .saturating_mul(100)
        .saturating_add(fraction);
    header(&mut out, args)?;
    row(&mut out, &current, &Snapshot::default(), args, elapsed)?;
    let Some(delay) = args.delay else {
        return Ok(());
    };
    for _ in 1..args.count.map_or(u64::MAX, NonZeroU64::get) {
        out.flush()?;
        thread::sleep(Duration::from_secs(delay.get()));
        let next = snapshot(&root)?;
        row(
            &mut out,
            &next,
            &current,
            args,
            delay.get().saturating_mul(100),
        )?;
        current = next;
    }
    Ok(())
}
fn main() -> io::Result<std::process::ExitCode> {
    Args::run(|| run(&Args::parse()).map(|()| std::process::ExitCode::SUCCESS))
}

#[derive(clap::Args)]
#[group(multiple = false)]
struct Report {
    #[arg(
        short = 's',
        long = "stats",
        conflicts_with = "forks",
        help = "Print a labeled memory, CPU and I/O summary"
    )]
    stats: bool,
    #[arg(short = 'f', long, help = "Print the total number of forks since boot")]
    forks: bool,
}
