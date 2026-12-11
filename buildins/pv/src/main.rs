use clap::Parser;
use cli_schema::Schema;
use std::{
    ffi::{OsStr, OsString},
    fs::File,
    io::{self, IsTerminal, Read, Write},
    os::fd::AsFd,
    process::ExitCode,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Parser, Schema)]
#[command(version, about)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "The switches independently select pipe-viewer input and output modes"
)]
struct Args {
    #[arg(short, long, help = "Suppress progress reporting")]
    quiet: bool,
    #[arg(
        short,
        long,
        help = "Write one numeric progress value per line to stderr"
    )]
    numeric: bool,
    #[arg(short, long, help = "Display progress when stderr is redirected")]
    force: bool,
    #[arg(
        short,
        long,
        help = "Show the transferred count (with -n, report the count directly)"
    )]
    bytes: bool,
    #[arg(
        short,
        long,
        help = "Count newline-terminated records instead of bytes"
    )]
    line_mode: bool,
    #[arg(
        short = '0',
        long,
        help = "Count NUL-terminated records instead of bytes"
    )]
    null: bool,
    #[arg(short, long, value_parser = quantity, value_name = "SIZE", help = "Set the expected byte or record count, optionally suffixed K, M, G or T")]
    size: Option<u64>,
    #[arg(
        short = 'S',
        long,
        help = "Stop copying after reaching the expected count"
    )]
    stop_at_size: bool,
    #[arg(short = 'L', long, value_parser = quantity, value_name = "BYTES", help = "Limit throughput to this many bytes per second")]
    rate_limit: Option<u64>,
    #[arg(short, long, default_value = "1", value_parser = interval, value_name = "SECONDS", help = "Set the progress refresh interval")]
    interval: Duration,
    #[arg(short = 'N', long, help = "Prefix the progress display with a name")]
    name: Option<String>,
    #[arg(
        value_name = "FILE",
        help = "Read files in order, using - or no operands for stdin"
    )]
    files: Vec<OsString>,
}

fn quantity(text: &str) -> Result<u64, String> {
    let (digits, power) = text
        .chars()
        .next_back()
        .and_then(|last| {
            "KMGT".find(last.to_ascii_uppercase()).map(|index| {
                (
                    text.strip_suffix(last).unwrap_or_default(),
                    index.saturating_add(1),
                )
            })
        })
        .unwrap_or((text, 0));
    digits
        .parse::<u64>()
        .ok()
        .and_then(|v| v.checked_mul(1024u64.checked_pow(power.try_into().ok()?)?))
        .ok_or_else(|| format!("invalid count {text}"))
}

fn interval(text: &str) -> Result<Duration, String> {
    let seconds: f64 = text.parse().map_err(|_| "expected a duration in seconds")?;
    Duration::try_from_secs_f64(seconds)
        .ok()
        .filter(|duration| !duration.is_zero())
        .map(|duration| duration.max(Duration::from_millis(100)))
        .ok_or_else(|| "interval must be positive".into())
}

fn input(name: &OsStr) -> io::Result<File> {
    if name == "-" {
        io::stdin().as_fd().try_clone_to_owned().map(File::from)
    } else {
        File::open(name)
    }
}

fn extent(args: &Args) -> Option<u64> {
    if args.size.is_some() || args.line_mode || args.null {
        return args.size.filter(|&n| n != 0);
    }
    args.files
        .iter()
        .try_fold(0u64, |count, name| {
            let meta = if name == "-" {
                return None;
            } else {
                std::fs::metadata(name).ok()?
            };
            meta.is_file()
                .then(|| count.checked_add(meta.len()))
                .flatten()
        })
        .filter(|&n| n > 0)
}

fn status(
    args: &Args,
    count: u64,
    size: Option<u64>,
    started: Instant,
    pulse: u64,
    done: bool,
) -> io::Result<()> {
    let mut output = io::stderr().lock();
    let percent = size.and_then(|n| {
        u128::from(count)
            .saturating_mul(100)
            .checked_div(u128::from(n))
    });
    if args.numeric {
        let value = if args.bytes {
            u128::from(count)
        } else {
            percent.unwrap_or_else(|| if count == 0 { 0 } else { u128::from(pulse) })
        };
        writeln!(output, "{value}")?;
    } else {
        let elapsed = started.elapsed().as_secs();
        if let Some(name) = &args.name {
            write!(output, "{name}: ")?;
        }
        let unit = if args.line_mode || args.null {
            "records"
        } else {
            "B"
        };
        write!(output, "{count} {unit}  {elapsed}s")?;
        if let Some(value) = percent {
            write!(output, "  {value}%")?;
        }
        if done {
            writeln!(output)?;
        } else {
            write!(output, "\r")?;
        }
    }
    output.flush()
}

fn monitor(
    args: &Args,
    count: &AtomicU64,
    size: Option<u64>,
    started: Instant,
    finished: &mpsc::Receiver<()>,
) -> io::Result<()> {
    let mut pulse = 0u64;
    loop {
        let done = !matches!(
            finished.recv_timeout(args.interval),
            Err(mpsc::RecvTimeoutError::Timeout)
        );
        pulse = pulse.saturating_add(2).checked_rem(200).unwrap_or_default();
        status(
            args,
            count.load(Ordering::Relaxed),
            size,
            started,
            pulse.min(200u64.saturating_sub(pulse)),
            done,
        )?;
        if done {
            return Ok(());
        }
    }
}

fn transfer(args: &Args, size: Option<u64>, count: &AtomicU64, started: Instant) -> io::Result<u8> {
    let mut bytes = 0u64;
    let delimiter = if args.null {
        Some(0)
    } else if args.line_mode {
        Some(b'\n')
    } else {
        None
    };
    let limit = size.filter(|_| args.stop_at_size);
    let rate = args.rate_limit.filter(|&n| n != 0);
    let capacity = rate
        .and_then(|n| usize::try_from(n.div_ceil(10)).ok())
        .unwrap_or(131_072)
        .clamp(1, 131_072);
    let mut buffer = vec![0; capacity];
    let mut output = File::from(io::stdout().as_fd().try_clone_to_owned()?);
    let mut failures = 0;
    for name in &args.files {
        let mut file = match input(name) {
            Ok(file) => file,
            Err(error) => {
                eprintln!("pv: {}: {error}", name.to_string_lossy());
                failures |= 2;
                continue;
            }
        };
        loop {
            let current = count.load(Ordering::Relaxed);
            let left = limit.map_or(u64::MAX, |bound| bound.saturating_sub(current));
            if left == 0 {
                return Ok(failures);
            }
            let max = if delimiter.is_none() {
                usize::try_from(left).unwrap_or(usize::MAX).min(capacity)
            } else {
                capacity
            };
            let available = buffer.get_mut(..max).unwrap_or_default();
            let n = match file.read(available) {
                Ok(0) => break,
                Ok(n) => n,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => {
                    eprintln!("pv: {}: {error}", name.to_string_lossy());
                    failures |= 16;
                    break;
                }
            };
            let mut block = available.get(..n).unwrap_or_default();
            let units = delimiter.map_or_else(
                || u64::try_from(n).unwrap_or(u64::MAX),
                |delimiter| {
                    let mut records = 0u64;
                    for index in memchr::memchr_iter(delimiter, block) {
                        records = records.saturating_add(1);
                        if records == left {
                            block = block.get(..=index).unwrap_or_default();
                            break;
                        }
                    }
                    records
                },
            );
            output.write_all(block)?;
            count.store(current.saturating_add(units), Ordering::Relaxed);
            bytes = bytes.saturating_add(u64::try_from(block.len()).unwrap_or(u64::MAX));
            if let Some(speed) = rate {
                let delay = u128::from(bytes)
                    .saturating_mul(1_000_000_000)
                    .checked_div(u128::from(speed))
                    .unwrap_or_default();
                thread::sleep(
                    Duration::from_nanos(u64::try_from(delay).unwrap_or(u64::MAX))
                        .saturating_sub(started.elapsed()),
                );
            }
        }
    }
    Ok(failures)
}

fn run(mut args: Args) -> io::Result<u8> {
    if args.files.is_empty() {
        args.files.push("-".into());
    }
    let visible = !args.quiet && (args.numeric || args.force || io::stderr().is_terminal());
    let size = extent(&args);
    let count = AtomicU64::new(0);
    let started = Instant::now();
    if !visible {
        return transfer(&args, size, &count, started);
    }
    let (finish, finished) = mpsc::channel();
    thread::scope(|scope| {
        let settings = &args;
        let counter = &count;
        let reporter = scope.spawn(move || monitor(settings, counter, size, started, &finished));
        let result = transfer(&args, size, &count, started);
        drop(finish);
        reporter
            .join()
            .map_err(|_| io::Error::other("reporter panicked"))??;
        result
    })
}

fn main() -> ExitCode {
    Args::run(|| match run(Args::parse()) {
        Ok(status) => ExitCode::from(status),
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("pv: {error}");
            ExitCode::from(16)
        }
    })
}
