use clap::Parser;
use cli_schema::Schema;
use nix::sys::{
    resource::{Usage, UsageWho, getrusage},
    time::{TimeVal, TimeValLike},
};
use nix::unistd::{SysconfVar, sysconf};
use std::{
    ffi::OsString,
    fs::OpenOptions,
    io::{self, Write},
    os::unix::{ffi::OsStrExt, process::ExitStatusExt},
    path::PathBuf,
    process::{Command, ExitCode, ExitStatus},
    time::{Duration, Instant},
};

const DEFAULT: &str = "%Uuser %Ssystem %Eelapsed %PCPU (%Xavgtext+%Davgdata %Mmaxresident)k\n%Iinputs+%Ooutputs (%Fmajor+%Rminor)pagefaults %Wswaps";
const PORTABLE: &str = "real %e\nuser %U\nsys %S";

const VERBOSE: &str = concat!(
    "\tCommand being timed: \"%C\"\n",
    "\tUser time (seconds): %U\n",
    "\tSystem time (seconds): %S\n",
    "\tPercent of CPU this job got: %P\n",
    "\tElapsed (wall clock) time (h:mm:ss or m:ss): %E\n",
    "\tAverage shared text size (kbytes): %X\n",
    "\tAverage unshared data size (kbytes): %D\n",
    "\tAverage stack size (kbytes): %p\n",
    "\tAverage total size (kbytes): %K\n",
    "\tMaximum resident set size (kbytes): %M\n",
    "\tAverage resident set size (kbytes): %t\n",
    "\tMajor (requiring I/O) page faults: %F\n",
    "\tMinor (reclaiming a frame) page faults: %R\n",
    "\tVoluntary context switches: %w\n",
    "\tInvoluntary context switches: %c\n",
    "\tSwaps: %W\n",
    "\tFile system inputs: %I\n",
    "\tFile system outputs: %O\n",
    "\tSocket messages sent: %s\n",
    "\tSocket messages received: %r\n",
    "\tSignals delivered: %k\n",
    "\tPage size (bytes): %Z\n",
    "\tExit status: %x",
);

#[derive(Parser, Schema)]
#[command(version, about, trailing_var_arg = true)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Independent reporting, file, and status switches"
)]
struct Args {
    #[arg(
        short = 'p',
        long = "portability",
        overrides_with = "format",
        help = "Write POSIX real, user and sys lines"
    )]
    portable: bool,
    #[arg(short = 'v', long, overrides_with_all = ["format", "portable"], help = "Print labeled timing, memory, I/O and process statistics")]
    verbose: bool,
    #[arg(
        short = 'f',
        long,
        value_name = "FORMAT",
        help = "Set the resource usage format"
    )]
    format: Option<String>,
    #[arg(
        short = 'o',
        long,
        value_name = "FILE",
        help = "Write timing information to FILE instead of stderr"
    )]
    output: Option<PathBuf>,
    #[arg(
        short = 'a',
        long,
        help = "Append timing information to the output file"
    )]
    append: bool,
    #[arg(
        short = 'q',
        long,
        help = "Suppress the extra status message on unsuccessful commands"
    )]
    quiet: bool,
    #[arg(value_name="COMMAND",required=true,num_args=1..,help="Command and arguments to measure")]
    command: Vec<OsString>,
}

struct Sample {
    elapsed: Duration,
    usage: Usage,
    status: u8,
    page_size: i64,
    ticks_per_second: u128,
}

fn seconds(out: &mut dyn Write, value: Duration) -> io::Result<()> {
    write!(
        out,
        "{}.{:02}",
        value.as_secs(),
        value.subsec_millis().div_euclid(10)
    )
}

fn cpu(value: TimeVal) -> Duration {
    Duration::from_micros(u64::try_from(value.num_microseconds()).unwrap_or(0))
}

fn elapsed(out: &mut dyn Write, value: Duration) -> io::Result<()> {
    let seconds = value.as_secs();
    if seconds >= 3600 {
        write!(
            out,
            "{}:{:02}:{:02}",
            seconds.div_euclid(3600),
            seconds.div_euclid(60).rem_euclid(60),
            seconds.rem_euclid(60)
        )
    } else {
        write!(
            out,
            "{}:{:02}.{:02}",
            seconds.div_euclid(60),
            seconds.rem_euclid(60),
            value.subsec_millis().div_euclid(10)
        )
    }
}

impl Sample {
    fn field(&self, out: &mut dyn Write, field: char, command: &[OsString]) -> io::Result<()> {
        let usage = &self.usage;
        match field {
            '%' => out.write_all(b"%"),
            'e' => seconds(out, self.elapsed),
            'E' => elapsed(out, self.elapsed),
            'U' => seconds(out, cpu(usage.user_time())),
            'S' => seconds(out, cpu(usage.system_time())),
            'P' => {
                let cpu = cpu(usage.user_time())
                    .saturating_add(cpu(usage.system_time()))
                    .as_millis();
                if let Some(percent) = cpu
                    .saturating_mul(100)
                    .checked_div(self.elapsed.as_millis())
                {
                    write!(out, "{percent}%")
                } else {
                    out.write_all(b"?%")
                }
            }
            'x' => write!(out, "{}", self.status),
            'C' => {
                for (index, arg) in command.iter().enumerate() {
                    if index > 0 {
                        out.write_all(b" ")?;
                    }
                    out.write_all(arg.as_bytes())?;
                }
                Ok(())
            }
            'M' => write!(
                out,
                "{}",
                if cfg!(target_vendor = "apple") {
                    usage.max_rss().div_euclid(1024)
                } else {
                    usage.max_rss()
                }
            ),
            'F' => write!(out, "{}", usage.major_page_faults()),
            'R' => write!(out, "{}", usage.minor_page_faults()),
            'I' => write!(out, "{}", usage.block_reads()),
            'O' => write!(out, "{}", usage.block_writes()),
            'W' => write!(out, "{}", usage.full_swaps()),
            'c' => write!(out, "{}", usage.involuntary_context_switches()),
            'w' => write!(out, "{}", usage.voluntary_context_switches()),
            'r' => write!(out, "{}", usage.ipc_receives()),
            's' => write!(out, "{}", usage.ipc_sends()),
            'k' => write!(out, "{}", usage.signals()),
            'Z' => write!(out, "{}", self.page_size),
            'X' | 'D' | 'p' | 'K' | 't' => {
                let total = cpu(usage.user_time()).saturating_add(cpu(usage.system_time()));
                let ticks = total
                    .as_micros()
                    .saturating_mul(self.ticks_per_second)
                    .div_euclid(1_000_000);
                let data = usage.unshared_data_integral();
                let stack = usage.unshared_stack_integral();
                let shared = usage.shared_integral();
                let integral = match field {
                    'X' => shared,
                    'D' => data.saturating_add(stack),
                    'p' => stack,
                    'K' => data.saturating_add(stack).saturating_add(shared),
                    _ => data,
                };
                write!(
                    out,
                    "{}",
                    u128::try_from(integral)
                        .unwrap_or(0)
                        .checked_div(ticks)
                        .unwrap_or(0)
                )
            }
            other => write!(out, "?{other}"),
        }
    }

    fn report(&self, out: &mut dyn Write, format: &str, command: &[OsString]) -> io::Result<()> {
        let mut chars = format.chars();
        while let Some(c) = chars.next() {
            match (c, chars.clone().next()) {
                ('%', Some(field)) => {
                    chars.next();
                    self.field(out, field, command)?;
                }
                ('\\', Some(esc)) => {
                    chars.next();
                    match esc {
                        'n' => out.write_all(b"\n")?,
                        't' => out.write_all(b"\t")?,
                        '\\' => out.write_all(b"\\")?,
                        other => write!(out, "?{other}")?,
                    }
                }
                _ => write!(out, "{c}")?,
            }
        }
        writeln!(out)
    }
}

fn exit_code(status: ExitStatus) -> u8 {
    u8::try_from(
        status
            .code()
            .or_else(|| status.signal().map(|s| 128i32.saturating_add(s)))
            .unwrap_or(1),
    )
    .unwrap_or(1)
}

fn run(args: &Args) -> io::Result<u8> {
    let mut out: Box<dyn Write> = if let Some(path) = &args.output {
        Box::new(
            OpenOptions::new()
                .write(true)
                .create(true)
                .append(args.append)
                .truncate(!args.append)
                .open(path)?,
        )
    } else {
        Box::new(io::stderr().lock())
    };
    let env_format = std::env::var("TIME").ok();
    let format = if args.verbose {
        VERBOSE
    } else if args.portable {
        PORTABLE
    } else {
        args.format
            .as_deref()
            .or(env_format.as_deref())
            .unwrap_or(DEFAULT)
    };
    let (program, arguments) = args
        .command
        .split_first()
        .ok_or_else(|| io::Error::other("missing command"))?;
    let start = Instant::now();
    let result = Command::new(program).args(arguments).status();
    let elapsed = start.elapsed();
    let status = match result {
        Ok(status) => {
            if !args.quiet && !status.success() {
                if let Some(signal) = status.signal() {
                    writeln!(out, "Command terminated by signal {signal}")?;
                } else {
                    writeln!(
                        out,
                        "Command exited with non-zero status {}",
                        exit_code(status)
                    )?;
                }
            }
            exit_code(status)
        }
        Err(err) => {
            eprintln!("time: {}: {err}", program.to_string_lossy());
            if err.kind() == io::ErrorKind::NotFound {
                127
            } else {
                126
            }
        }
    };
    let sample = Sample {
        elapsed,
        usage: getrusage(UsageWho::RUSAGE_CHILDREN)?,
        page_size: sysconf(SysconfVar::PAGE_SIZE)?.unwrap_or(0),
        ticks_per_second: u128::try_from(sysconf(SysconfVar::CLK_TCK)?.unwrap_or(0)).unwrap_or(0),
        status,
    };
    sample.report(&mut out, format, &args.command)?;
    out.flush()?;
    Ok(status)
}

fn main() -> ExitCode {
    Args::run(|| match run(&Args::parse()) {
        Ok(status) => ExitCode::from(status),
        Err(err) => {
            eprintln!("time: {err}");
            ExitCode::FAILURE
        }
    })
}
