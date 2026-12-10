use clap::Parser;
use cli_schema::Schema;
use nix::{
    errno::Errno,
    sys::signal::{SigSet, SigmaskHow, Signal, kill, killpg},
    unistd::{Pid, tcgetpgrp, tcsetpgrp},
};
use signal_hook::{
    consts::signal::{SIGCHLD, SIGHUP, SIGINT, SIGQUIT, SIGTERM},
    iterator::Signals,
};
use std::{
    ffi::OsString,
    fs::File,
    io,
    os::unix::process::{CommandExt, ExitStatusExt},
    process::{Child, Command, ExitCode},
    str::FromStr,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short = 's', long, value_name = "SIGNAL", default_value = "TERM", value_parser = signal, help = "Send this signal when time runs out")]
    signal: Signal,
    #[arg(short = 'k', long, value_name = "DURATION", value_parser = duration, help = "Send KILL this long after the initial timeout signal")]
    kill_after: Option<Duration>,
    #[arg(long, help = "Report the command's exit status when timing out")]
    preserve_status: bool,
    #[arg(
        long,
        help = "Share the terminal process group and signal only the command"
    )]
    foreground: bool,
    #[arg(short = 'v', long, help = "Report signals sent by timeout")]
    verbose: bool,
    #[arg(value_name = "DURATION", value_parser = duration, help = "Time limit with optional s, m, h, or d suffix; zero disables the deadline")]
    limit: Duration,
    #[arg(
        required = true,
        trailing_var_arg = true,
        value_name = "COMMAND",
        help = "Program followed by its arguments"
    )]
    command: Vec<OsString>,
}

fn signal(text: &str) -> Result<Signal, String> {
    let upper = text.to_ascii_uppercase();
    if let Ok(number) = upper.parse::<i32>() {
        return Signal::try_from(number).map_err(|e| e.to_string());
    }
    Signal::from_str(&format!(
        "SIG{}",
        upper.strip_prefix("SIG").unwrap_or(&upper)
    ))
    .map_err(|e| e.to_string())
}

fn duration(text: &str) -> Result<Duration, String> {
    let (number, factor) = [('s', 1.0), ('m', 60.0), ('h', 3600.0), ('d', 86400.0)]
        .iter()
        .find_map(|(suffix, multiplier)| {
            text.strip_suffix(*suffix)
                .map(|number| (number, *multiplier))
        })
        .unwrap_or((text, 1.0));
    Duration::try_from_secs_f64(number.parse::<f64>().map_err(|e| e.to_string())? * factor)
        .map_err(|e| e.to_string())
}

fn deadline(limit: Duration) -> io::Result<Option<Instant>> {
    if limit.is_zero() {
        return Ok(None);
    }
    Instant::now()
        .checked_add(limit)
        .map(Some)
        .ok_or_else(|| io::Error::other("duration exceeds the system clock range"))
}

struct ForegroundTerminal {
    terminal: File,
    child_group: Pid,
}

impl ForegroundTerminal {
    fn hand_over(child_group: Pid) -> io::Result<Option<Self>> {
        let Ok(terminal) = File::open("/dev/tty") else {
            return Ok(None);
        };
        if tcgetpgrp(&terminal) != Ok(Pid::this()) {
            return Ok(None);
        }
        match tcsetpgrp(&terminal, child_group) {
            Ok(()) => {}
            Err(Errno::ESRCH | Errno::EPERM) => return Ok(None),
            Err(error) => return Err(error.into()),
        }
        let guard = Self {
            terminal,
            child_group,
        };
        match killpg(child_group, Signal::SIGCONT) {
            Ok(()) | Err(Errno::ESRCH) => Ok(Some(guard)),
            Err(error) => Err(error.into()),
        }
    }
}

impl Drop for ForegroundTerminal {
    fn drop(&mut self) {
        if tcgetpgrp(&self.terminal) == Ok(self.child_group) {
            let mut blocked = SigSet::empty();
            blocked.add(Signal::SIGTTOU);
            if let Ok(previous) = blocked.thread_swap_mask(SigmaskHow::SIG_BLOCK) {
                let _ = tcsetpgrp(&self.terminal, Pid::this());
                let _ = previous.thread_set_mask();
            }
        }
    }
}

impl Args {
    fn send(&self, pid: Pid, signal: Signal) -> io::Result<()> {
        if self.verbose {
            eprintln!(
                "timeout: sending signal {signal} to {}",
                self.command
                    .first()
                    .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
            );
        }
        let result = if self.foreground {
            kill(pid, signal)
        } else {
            killpg(pid, signal)
        };
        match result {
            Ok(()) | Err(Errno::ESRCH) => Ok(()),
            Err(error) => Err(io::Error::from(error)),
        }
    }

    fn monitor(
        &self,
        child: &mut Child,
        pid: Pid,
        signals: &mpsc::Receiver<i32>,
        mut until: Option<Instant>,
    ) -> io::Result<u8> {
        let _terminal = if self.foreground {
            None
        } else {
            ForegroundTerminal::hand_over(pid)?
        };
        let mut expired = false;
        let mut killed = false;
        let mut awaiting_kill = false;
        loop {
            if let Some(status) = child.try_wait()? {
                let natural = status
                    .code()
                    .or_else(|| status.signal().map(|n| n.saturating_add(128)))
                    .and_then(|code| u8::try_from(code).ok())
                    .unwrap_or(125);
                return Ok(if killed || status.signal() == Some(nix::libc::SIGKILL) {
                    137
                } else if expired && !self.preserve_status {
                    124
                } else {
                    natural
                });
            }
            let event = if let Some(end) = until {
                match signals.recv_timeout(end.saturating_duration_since(Instant::now())) {
                    Ok(code) => Some(code),
                    Err(mpsc::RecvTimeoutError::Timeout) => None,
                    Err(error) => return Err(io::Error::other(error)),
                }
            } else {
                Some(signals.recv().map_err(io::Error::other)?)
            };
            match event {
                Some(SIGCHLD) => {}
                Some(code) => {
                    let signal = Signal::try_from(code).map_err(io::Error::other)?;
                    self.send(pid, signal)?;
                    if !awaiting_kill
                        && let Some(grace) = self.kill_after
                        && !grace.is_zero()
                    {
                        until = deadline(grace)?;
                        awaiting_kill = true;
                    }
                }
                None => {
                    let sig = if awaiting_kill {
                        Signal::SIGKILL
                    } else {
                        self.signal
                    };
                    self.send(pid, sig)?;
                    if !self.foreground && !matches!(sig, Signal::SIGKILL | Signal::SIGCONT) {
                        self.send(pid, Signal::SIGCONT)?;
                    }
                    killed = sig == Signal::SIGKILL;
                    until = if awaiting_kill {
                        None
                    } else {
                        self.kill_after.map(deadline).transpose()?.flatten()
                    };
                    awaiting_kill = true;
                    expired = true;
                }
            }
        }
    }

    fn execute(&self) -> io::Result<u8> {
        let until = deadline(self.limit)?;
        if let Some(extra) = self.kill_after {
            deadline(extra)?;
        }
        let (name, arguments) = self
            .command
            .split_first()
            .ok_or_else(|| io::Error::other("missing command"))?;
        let mut signals = Signals::new([SIGCHLD, SIGHUP, SIGINT, SIGQUIT, SIGTERM])?;
        let handle = signals.handle();
        let (sender, receiver) = mpsc::channel();
        let listener = thread::Builder::new().spawn(move || {
            for event in signals.forever() {
                if sender.send(event).is_err() {
                    break;
                }
            }
        })?;
        let mut command = Command::new(name);
        command.args(arguments);
        if !self.foreground {
            command.process_group(0);
        }
        let result = match command.spawn() {
            Ok(mut child) => {
                let pid = Pid::from_raw(i32::try_from(child.id()).map_err(io::Error::other)?);
                let status = self.monitor(&mut child, pid, &receiver, until);
                if status.is_err() {
                    let _ = self.send(pid, Signal::SIGKILL);
                    let _ = child.wait();
                }
                status
            }
            Err(error) => {
                eprintln!("timeout: {}: {error}", name.to_string_lossy());
                Ok(if error.kind() == io::ErrorKind::NotFound {
                    127
                } else {
                    126
                })
            }
        };
        handle.close();
        listener
            .join()
            .map_err(|_| io::Error::other("signal listener failed"))?;
        result
    }
}

fn main() -> ExitCode {
    Args::run(|| match Args::parse().execute() {
        Ok(status) => ExitCode::from(status),
        Err(error) => {
            eprintln!("timeout: {error}");
            ExitCode::from(125)
        }
    })
}
