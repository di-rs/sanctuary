use clap::Parser;
use cli_schema::Schema;
use std::{
    io::{self, Write},
    num::NonZeroU32,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short, long, required = true, help = "Inspect an existing process")]
    pid: bool,
    #[arg(short, long, help = "Display CPUs as a list")]
    cpu_list: bool,
    #[arg(short, long, help = "Read every thread")]
    all_tasks: bool,
    #[arg(help = "Positive process ID")]
    process: NonZeroU32,
}

fn list(text: &str) -> io::Result<String> {
    let invalid = || io::Error::other("invalid CPU range");
    let mut result = Vec::new();
    for segment in text.split(',') {
        let (first, last) = segment.split_once('-').unwrap_or((segment, segment));
        let first = first.parse::<u32>().map_err(|_| invalid())?;
        let last = last.parse::<u32>().map_err(|_| invalid())?;
        match last.checked_sub(first).ok_or_else(invalid)? {
            0 => result.push(first.to_string()),
            1 => result.push(format!("{first},{last}")),
            _ => result.push(format!("{first}-{last}")),
        }
    }
    Ok(result.join(","))
}
fn run(args: &Args) -> io::Result<()> {
    let root = cli_proc::root();
    let mut out = io::stdout().lock();
    for id in cli_proc::task_ids(&root, args.process.get(), args.all_tasks)? {
        let status = cli_proc::read(&root, &format!("{id}/status"))?;
        let (key, label) = if args.cpu_list {
            ("Cpus_allowed_list:", "list")
        } else {
            ("Cpus_allowed:", "mask")
        };
        let raw = status
            .lines()
            .find_map(|l| l.strip_prefix(key))
            .ok_or_else(|| io::Error::other("missing CPU affinity"))?
            .trim();
        let value = if args.cpu_list {
            list(raw)?
        } else {
            if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_hexdigit() || b == b',') {
                return Err(io::Error::other("invalid CPU affinity mask"));
            }
            let mask = raw.replace(',', "");
            let trimmed = mask.trim_start_matches('0');
            if trimmed.is_empty() {
                "0".into()
            } else {
                trimmed.to_ascii_lowercase()
            }
        };
        writeln!(out, "pid {id}'s current affinity {label}: {value}")?;
    }
    Ok(())
}
fn main() -> io::Result<std::process::ExitCode> {
    Args::run(|| run(&Args::parse()).map(|()| std::process::ExitCode::SUCCESS))
}
