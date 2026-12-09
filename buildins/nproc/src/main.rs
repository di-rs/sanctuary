use clap::Parser;
use cli_schema::Schema;
use std::{
    env,
    io::{self, Write},
    num::NonZeroUsize,
    process::ExitCode,
    thread,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        long,
        help = "Count installed processors and disregard OpenMP settings"
    )]
    all: bool,
    #[arg(
        long,
        default_value_t = 0,
        value_name = "N",
        help = "Omit up to N processors, retaining at least one"
    )]
    ignore: usize,
}

fn available() -> usize {
    thread::available_parallelism().map_or(1, NonZeroUsize::get)
}

#[cfg(target_os = "linux")]
fn installed() -> usize {
    use nix::unistd::{SysconfVar, sysconf};
    sysconf(SysconfVar::_NPROCESSORS_CONF)
        .ok()
        .flatten()
        .and_then(|n| usize::try_from(n).ok())
        .filter(|&n| n > 0)
        .unwrap_or_else(available)
}

#[cfg(not(target_os = "linux"))]
fn installed() -> usize {
    available()
}

fn omp_count(name: &str) -> Option<usize> {
    env::var(name)
        .ok()?
        .split(',')
        .next()?
        .trim()
        .parse::<NonZeroUsize>()
        .ok()
        .map(NonZeroUsize::get)
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let count = if args.all {
            installed()
        } else {
            let threads = omp_count("OMP_NUM_THREADS").unwrap_or_else(available);
            omp_count("OMP_THREAD_LIMIT").map_or(threads, |limit| threads.min(limit))
        };
        writeln!(
            io::stdout().lock(),
            "{}",
            count.saturating_sub(args.ignore).max(1)
        )?;
        Ok(ExitCode::SUCCESS)
    })
}
