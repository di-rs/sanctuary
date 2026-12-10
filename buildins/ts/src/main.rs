use chrono::{
    DateTime, Local, TimeDelta, Utc,
    format::{Item, StrftimeItems},
};
use clap::Parser;
use cli_schema::Schema;
use std::{
    io::{self, BufRead, Write},
    process::ExitCode,
    time::{Instant, SystemTime},
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'i',
        overrides_with = "since_start",
        help = "Measure the interval since the previous line"
    )]
    interval: bool,
    #[arg(
        short = 's',
        overrides_with = "interval",
        help = "Measure time since startup"
    )]
    since_start: bool,
    #[arg(short = 'm', help = "Measure elapsed time with the monotonic clock")]
    monotonic: bool,
    #[arg(
        value_name = "FORMAT",
        help = "Format the timestamp with strftime directives"
    )]
    format: Option<String>,
}

fn stamp(start: Instant, wall_start: DateTime<Utc>, monotonic: bool) -> io::Result<DateTime<Utc>> {
    if !monotonic {
        return Ok(SystemTime::now().into());
    }
    let elapsed = TimeDelta::from_std(start.elapsed()).map_err(io::Error::other)?;
    wall_start
        .checked_add_signed(elapsed)
        .ok_or_else(|| io::Error::other("timestamp overflow"))
}

fn run(args: &Args) -> io::Result<()> {
    let relative = args.since_start || args.interval;
    let default_format = if relative {
        "%H:%M:%S"
    } else {
        "%b %d %H:%M:%S"
    };
    let pattern = args.format.as_deref().unwrap_or(default_format);
    let hires = args.monotonic
        || ["%.S", "%.s", "%.T"]
            .iter()
            .any(|token| pattern.contains(token));
    let format = pattern
        .replace("%.S", "%S%.6f")
        .replace("%.s", "%s%.6f")
        .replace("%.T", "%T%.6f");
    let items: Vec<_> = StrftimeItems::new(&format).collect();
    if items.contains(&Item::Error) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid timestamp format",
        ));
    }
    let start = Instant::now();
    let wall_start = DateTime::from(SystemTime::now());
    let mut previous = wall_start;
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut line = Vec::new();
    while input.read_until(b'\n', &mut line)? != 0 {
        let now = stamp(start, wall_start, args.monotonic)?;
        if relative {
            let since = if args.interval { previous } else { wall_start };
            let elapsed = if hires {
                DateTime::UNIX_EPOCH
                    .checked_add_signed(now.signed_duration_since(since))
                    .ok_or_else(|| io::Error::other("timestamp overflow"))?
            } else {
                DateTime::from_timestamp(now.timestamp().saturating_sub(since.timestamp()), 0)
                    .ok_or_else(|| io::Error::other("timestamp overflow"))?
            };
            write!(output, "{} ", elapsed.format_with_items(items.iter()))?;
        } else {
            write!(
                output,
                "{} ",
                now.with_timezone(&Local).format_with_items(items.iter())
            )?;
        }
        output.write_all(&line)?;
        output.flush()?;
        previous = now;
        line.clear();
    }
    Ok(())
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| run(&Args::parse()).map(|()| ExitCode::SUCCESS))
}
