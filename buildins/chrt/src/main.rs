use clap::Parser;
use cli_schema::Schema;
use std::{
    io::{self, Write},
    process,
};
#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short,
        long,
        required_unless_present = "max",
        conflicts_with = "max",
        help = "Inspect an existing process"
    )]
    pid: bool,
    #[arg(short, long, help = "Read every thread", requires = "pid")]
    all_tasks: bool,
    #[arg(short, long, help = "Print Linux scheduling priority ranges")]
    max: bool,
    #[arg(
        required_unless_present = "max",
        conflicts_with = "max",
        help = "Process ID; zero selects the calling process"
    )]
    process: Option<u32>,
}
const POLICIES: [(u32, &str); 7] = [
    (0, "OTHER"),
    (1, "FIFO"),
    (2, "RR"),
    (3, "BATCH"),
    (5, "IDLE"),
    (6, "DEADLINE"),
    (7, "EXT"),
];
fn run(args: &Args) -> io::Result<()> {
    let mut out = io::stdout().lock();
    if args.max {
        for (n, label) in POLICIES.into_iter().take(6) {
            let range = if matches!(n, 1 | 2) { "1/99" } else { "0/0" };
            writeln!(out, "SCHED_{label} min/max priority\t: {range}")?;
        }
        return Ok(());
    }
    let root = cli_proc::root();
    let pid = args.process.filter(|&n| n != 0).unwrap_or_else(process::id);
    for id in cli_proc::task_ids(&root, pid, args.all_tasks)? {
        let path = root.join("proc").join(id.to_string()).join("stat");
        let data = std::fs::read(path)?;
        let tail = data.rsplitn(2, |&b| b == b')').next().unwrap_or_default();
        let invalid = || io::Error::other("invalid scheduler fields in procfs");
        let mut fields = std::str::from_utf8(tail)
            .map_err(|_| invalid())?
            .split_ascii_whitespace()
            .skip(37);
        let priority = fields
            .next()
            .ok_or_else(invalid)?
            .parse::<u32>()
            .map_err(|_| invalid())?;
        let policy = fields
            .next()
            .ok_or_else(invalid)?
            .parse::<u32>()
            .map_err(|_| invalid())?;
        let label = POLICIES
            .iter()
            .find(|(n, _)| *n == policy)
            .ok_or_else(|| io::Error::other("unknown scheduling policy"))?
            .1;
        writeln!(
            out,
            "pid {id}'s current scheduling policy: SCHED_{label}\npid {id}'s current scheduling priority: {priority}"
        )?;
    }
    Ok(())
}
fn main() -> io::Result<std::process::ExitCode> {
    Args::run(|| run(&Args::parse()).map(|()| std::process::ExitCode::SUCCESS))
}
