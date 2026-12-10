use clap::Parser;
use cli_schema::Schema;
use std::io;
#[derive(Parser, Schema)]
#[command(version, about)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each resource can be selected independently."
)]
struct Args {
    #[arg(short, long, help = "Process ID; zero selects the calling process")]
    pid: Option<u32>,
    #[arg(
        short = 'o',
        long,
        value_delimiter = ',',
        default_value = "RESOURCE,DESCRIPTION,SOFT,HARD,UNITS",
        help = "Choose columns"
    )]
    output: Vec<String>,
    #[arg(long, help = "Use unaligned output")]
    raw: bool,
    #[arg(long, help = "Omit headings")]
    noheadings: bool,
    #[arg(short = 'v', long = "as", help = "Inspect address space limit")]
    resource_as: bool,
    #[arg(short = 'c', long = "core", help = "Inspect max core file size")]
    resource_core: bool,
    #[arg(short = 't', long = "cpu", help = "Inspect CPU time")]
    resource_cpu: bool,
    #[arg(short = 'd', long = "data", help = "Inspect max data size")]
    resource_data: bool,
    #[arg(short = 'f', long = "fsize", help = "Inspect max file size")]
    resource_fsize: bool,
    #[arg(
        short = 'x',
        long = "locks",
        help = "Inspect max number of file locks held"
    )]
    resource_locks: bool,
    #[arg(
        short = 'l',
        long = "memlock",
        help = "Inspect max locked-in-memory address space"
    )]
    resource_memlock: bool,
    #[arg(
        short = 'q',
        long = "msgqueue",
        help = "Inspect max bytes in POSIX mqueues"
    )]
    resource_msgqueue: bool,
    #[arg(
        short = 'e',
        long = "nice",
        help = "Inspect max nice prio allowed to raise"
    )]
    resource_nice: bool,
    #[arg(
        short = 'n',
        long = "nofile",
        help = "Inspect max number of open files"
    )]
    resource_nofile: bool,
    #[arg(short = 'u', long = "nproc", help = "Inspect max number of processes")]
    resource_nproc: bool,
    #[arg(short = 'm', long = "rss", help = "Inspect max resident set size")]
    resource_rss: bool,
    #[arg(short = 'r', long = "rtprio", help = "Inspect max real-time priority")]
    resource_rtprio: bool,
    #[arg(
        short = 'y',
        long = "rttime",
        help = "Inspect timeout for real-time tasks"
    )]
    resource_rttime: bool,
    #[arg(
        short = 'i',
        long = "sigpending",
        help = "Inspect max number of pending signals"
    )]
    resource_sigpending: bool,
    #[arg(short = 's', long = "stack", help = "Inspect max stack size")]
    resource_stack: bool,
}

const RESOURCES: [(&str, &str, &str, &str); 16] = [
    ("AS", "Max address space", "address space limit", "bytes"),
    ("CORE", "Max core file size", "max core file size", "bytes"),
    ("CPU", "Max cpu time", "CPU time", "seconds"),
    ("DATA", "Max data size", "max data size", "bytes"),
    ("FSIZE", "Max file size", "max file size", "bytes"),
    (
        "LOCKS",
        "Max file locks",
        "max number of file locks held",
        "locks",
    ),
    (
        "MEMLOCK",
        "Max locked memory",
        "max locked-in-memory address space",
        "bytes",
    ),
    (
        "MSGQUEUE",
        "Max msgqueue size",
        "max bytes in POSIX mqueues",
        "bytes",
    ),
    (
        "NICE",
        "Max nice priority",
        "max nice prio allowed to raise",
        "",
    ),
    (
        "NOFILE",
        "Max open files",
        "max number of open files",
        "files",
    ),
    (
        "NPROC",
        "Max processes",
        "max number of processes",
        "processes",
    ),
    ("RSS", "Max resident set", "max resident set size", "bytes"),
    (
        "RTPRIO",
        "Max realtime priority",
        "max real-time priority",
        "",
    ),
    (
        "RTTIME",
        "Max realtime timeout",
        "timeout for real-time tasks",
        "microsecs",
    ),
    (
        "SIGPENDING",
        "Max pending signals",
        "max number of pending signals",
        "signals",
    ),
    ("STACK", "Max stack size", "max stack size", "bytes"),
];
fn limit_values(
    snapshot: Option<&str>,
    pid: u32,
    resource: &str,
    prefix: &str,
) -> io::Result<Option<(String, String)>> {
    if let Some(text) = snapshot {
        let Some(mut values) = text
            .lines()
            .find_map(|l| {
                l.strip_prefix(prefix)
                    .filter(|s| s.starts_with(char::is_whitespace))
            })
            .map(str::split_ascii_whitespace)
        else {
            return Ok(None);
        };
        let soft = values
            .next()
            .ok_or_else(|| io::Error::other("missing soft limit"))?;
        let hard = values
            .next()
            .ok_or_else(|| io::Error::other("missing hard limit"))?;
        return Ok(Some((soft.into(), hard.into())));
    }
    live_limits(pid, resource).map(Some)
}
#[cfg(target_os = "linux")]
fn live_limits(pid: u32, resource: &str) -> io::Result<(String, String)> {
    let pid = i32::try_from(pid).map_err(io::Error::other)?;
    let number = format!("RLIMIT_{resource}")
        .parse::<rlimit::Resource>()
        .map_err(io::Error::other)?;
    let (mut soft, mut hard) = (0, 0);
    rlimit::prlimit(pid, number, None, Some((&mut soft, &mut hard)))?;
    let render = |v: u64| {
        if v == rlimit::INFINITY {
            "unlimited".into()
        } else {
            v.to_string()
        }
    };
    Ok((render(soft), render(hard)))
}
#[cfg(not(target_os = "linux"))]
fn live_limits(_: u32, _: &str) -> io::Result<(String, String)> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "live process limits require Linux",
    ))
}
fn run(args: &Args) -> io::Result<()> {
    let selected = [
        args.resource_as,
        args.resource_core,
        args.resource_cpu,
        args.resource_data,
        args.resource_fsize,
        args.resource_locks,
        args.resource_memlock,
        args.resource_msgqueue,
        args.resource_nice,
        args.resource_nofile,
        args.resource_nproc,
        args.resource_rss,
        args.resource_rtprio,
        args.resource_rttime,
        args.resource_sigpending,
        args.resource_stack,
    ];
    let root = cli_proc::root();
    let pid = args
        .pid
        .filter(|&n| n != 0)
        .map_or_else(|| "self".into(), |n| n.to_string());
    let limits = (std::env::var_os("SANCTUARY_SYSROOT").is_some())
        .then(|| cli_proc::read(&root, &format!("{pid}/limits")))
        .transpose()?;
    let cols = args
        .output
        .iter()
        .map(|c| c.to_ascii_uppercase())
        .collect::<Vec<_>>();
    if cols.iter().any(|c| {
        !matches!(
            c.as_str(),
            "SOFT" | "HARD" | "UNITS" | "DESCRIPTION" | "RESOURCE"
        )
    }) {
        return Err(io::Error::other("unknown output column"));
    }
    let right = cols
        .iter()
        .map(|s| matches!(s.as_str(), "SOFT" | "HARD"))
        .collect::<Vec<_>>();
    let all = selected.iter().all(|value| !value);
    let mut rows = Vec::new();
    for ((resource, prefix, description, units), selected) in RESOURCES.into_iter().zip(selected) {
        if !all && !selected {
            continue;
        }
        let Some((soft, hard)) = limit_values(
            limits.as_deref(),
            args.pid.unwrap_or_default(),
            resource,
            prefix,
        )?
        else {
            continue;
        };
        rows.push(
            cols.iter()
                .map(|s| match s.as_str() {
                    "SOFT" => soft.clone(),
                    "HARD" => hard.clone(),
                    "UNITS" => units.to_owned(),
                    "DESCRIPTION" if args.raw => description.replace(' ', "\\x20"),
                    "DESCRIPTION" => description.to_owned(),
                    _ => resource.to_owned(),
                })
                .collect(),
        );
    }
    cli_sysfs::table(
        &mut io::stdout().lock(),
        &cols,
        &rows,
        &right,
        args.raw,
        !args.noheadings,
    )
}
fn main() -> io::Result<std::process::ExitCode> {
    Args::run(|| run(&Args::parse()).map(|()| std::process::ExitCode::SUCCESS))
}
