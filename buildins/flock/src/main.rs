use clap::Parser;
use cli_schema::Schema;
use nix::{
    errno::Errno,
    fcntl::{FcntlArg, FdFlag, FlockArg, OFlag, fcntl, open},
    sys::stat::Mode,
};
use std::{
    ffi::{OsStr, OsString},
    io,
    os::{
        fd::{AsRawFd, OwnedFd, RawFd},
        unix::process::{CommandExt, ExitStatusExt},
    },
    path::{Path, PathBuf},
    process::{Command, ExitCode},
    time::{Duration, Instant},
};

#[derive(Parser, Schema)]
#[command(version, about, trailing_var_arg = true)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "The command provides independent util-linux locking modes and execution switches"
)]
struct Args {
    #[arg(short='s',long,overrides_with_all=["exclusive","unlock"],help="Acquire a shared lock")]
    shared: bool,
    #[arg(short='x',visible_short_alias='e',long,overrides_with_all=["shared","unlock"],help="Acquire an exclusive lock (default)")]
    exclusive: bool,
    #[arg(short='u',long,overrides_with_all=["shared","exclusive"],help="Release the inherited lock")]
    unlock: bool,
    #[arg(
        short = 'n',
        long,
        visible_alias = "nb",
        help = "Return immediately if the lock is unavailable"
    )]
    nonblock: bool,
    #[arg(short='w',long,value_name="SECONDS",value_parser=parse_duration,help="Wait at most SECONDS for the lock")]
    timeout: Option<Duration>,
    #[arg(
        short = 'E',
        long,
        default_value_t = 1,
        value_name = "CODE",
        help = "Exit status for contention or timeout"
    )]
    conflict_exit_code: u8,
    #[arg(
        short = 'o',
        long,
        conflicts_with = "no_fork",
        help = "Do not pass the lock descriptor to the command"
    )]
    close: bool,
    #[arg(
        short = 'F',
        long,
        help = "Replace this process with the command while holding the lock"
    )]
    no_fork: bool,
    #[arg(
        value_name = "FILE|FD",
        help = "Lock file, directory, or an inherited descriptor when no command is given"
    )]
    lock: PathBuf,
    #[arg(value_name="COMMAND",allow_hyphen_values=true,num_args=0..,help="Program and arguments, or -c followed by a single shell command")]
    command: Vec<OsString>,
}

fn parse_duration(text: &str) -> Result<Duration, String> {
    let seconds = text.parse::<f64>().map_err(|e| e.to_string())?;
    Duration::try_from_secs_f64(seconds).map_err(|e| e.to_string())
}

fn open_file(path: &Path) -> io::Result<OwnedFd> {
    let flags = OFlag::O_RDONLY | OFlag::O_CLOEXEC | OFlag::O_NOCTTY | OFlag::O_NONBLOCK;
    match open(
        path,
        flags | OFlag::O_CREAT,
        Mode::from_bits_truncate(0o666),
    ) {
        Err(Errno::EISDIR | Errno::EROFS | Errno::EACCES) => Ok(open(path, flags, Mode::empty())?),
        result => Ok(result?),
    }
}

#[expect(
    deprecated,
    reason = "A numeric shell descriptor belongs to the parent and its lock must survive this process exiting"
)]
fn lock_fd(fd: RawFd, operation: FlockArg) -> nix::Result<()> {
    nix::fcntl::flock(fd, operation)
}

fn acquire(fd: RawFd, args: &Args) -> io::Result<bool> {
    let limited = args.timeout.is_some() || args.nonblock;
    let method = match (args.unlock, args.shared, limited) {
        (true, _, _) => FlockArg::Unlock,
        (false, true, false) => FlockArg::LockShared,
        (false, true, true) => FlockArg::LockSharedNonblock,
        (false, false, false) => FlockArg::LockExclusive,
        (false, false, true) => FlockArg::LockExclusiveNonblock,
    };
    let start = Instant::now();
    loop {
        match lock_fd(fd, method) {
            Ok(()) => return Ok(true),
            Err(Errno::EINTR) => {}
            Err(Errno::EAGAIN) => {
                let left = args
                    .timeout
                    .unwrap_or_default()
                    .saturating_sub(start.elapsed());
                if args.nonblock || left.is_zero() {
                    return Ok(false);
                }
                std::thread::sleep(left.min(Duration::from_millis(10)));
            }
            Err(err) => return Err(err.into()),
        }
    }
}

fn child(args: &[OsString]) -> io::Result<Command> {
    let Some((program, rest)) = args.split_first() else {
        return Err(io::Error::other("missing command"));
    };
    if program == OsStr::new("-c") || program == OsStr::new("--command") {
        let [line] = rest else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "-c requires one shell command string",
            ));
        };
        let mut command =
            Command::new(std::env::var_os("SHELL").unwrap_or_else(|| OsString::from("/bin/sh")));
        command.arg("-c").arg(line);
        Ok(command)
    } else {
        let mut command = Command::new(program);
        command.args(rest);
        Ok(command)
    }
}

fn run(args: &Args) -> io::Result<u8> {
    if args.command.is_empty() {
        let fd = args
            .lock
            .to_str()
            .and_then(|s| s.parse::<RawFd>().ok())
            .filter(|fd| *fd >= 0)
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "file descriptor must be a nonnegative integer",
                )
            })?;
        return Ok(if acquire(fd, args)? {
            0
        } else {
            args.conflict_exit_code
        });
    }
    let mut command = child(&args.command)?;
    let file = open_file(&args.lock)?;
    if !acquire(file.as_raw_fd(), args)? {
        return Ok(args.conflict_exit_code);
    }
    if !args.close {
        fcntl(&file, FcntlArg::F_SETFD(FdFlag::empty()))?;
    }
    let error = if args.no_fork {
        command.exec()
    } else {
        match command.status() {
            Ok(status) => {
                return Ok(u8::try_from(
                    status
                        .code()
                        .or_else(|| status.signal().map(|s| 128i32.saturating_add(s)))
                        .unwrap_or(1),
                )
                .unwrap_or(1));
            }
            Err(err) => err,
        }
    };
    eprintln!(
        "flock: {}: {error}",
        command.get_program().to_string_lossy()
    );
    Ok(if error.kind() == io::ErrorKind::NotFound {
        69
    } else {
        71
    })
}

fn main() -> ExitCode {
    Args::run(|| match run(&Args::parse()) {
        Ok(status) => ExitCode::from(status),
        Err(err) => {
            eprintln!("flock: {err}");
            ExitCode::from(if err.kind() == io::ErrorKind::InvalidInput {
                64
            } else {
                66
            })
        }
    })
}
