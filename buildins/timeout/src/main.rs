use clap::Parser;
use cli_schema::Schema;
use nix::{
    errno::Errno,
    sys::signal::{SigSet, SigmaskHow, Signal, kill, killpg},
    sys::wait::{WaitPidFlag, WaitStatus, waitpid},
    unistd::{Pid, tcgetpgrp, tcsetpgrp},
};
use signal_hook::{
    consts::signal::{SIGALRM, SIGCHLD, SIGHUP, SIGINT, SIGQUIT, SIGTERM},
    iterator::Signals,
};
use std::{
    ffi::OsString,
    fs::File,
    io,
    os::unix::process::CommandExt,
    process::{Command, ExitCode},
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

#[expect(
    clippy::as_conversions,
    reason = "nix Signal is a repr(i32) enum with libc signal discriminants"
)]
const fn signal_number(signal: Signal) -> i32 {
    signal as i32
}

fn duration(text: &str) -> Result<Duration, String> {
    let (number, factor) = [('s', 1.0), ('m', 60.0), ('h', 3600.0), ('d', 86400.0)]
        .iter()
        .find_map(|(suffix, multiplier)| {
            text.strip_suffix(*suffix)
                .map(|number| (number, *multiplier))
        })
        .unwrap_or((text, 1.0));
    let seconds = number.parse::<f64>().map_err(|e| e.to_string())? * factor;
    let interval = Duration::try_from_secs_f64(seconds).map_err(|e| e.to_string())?;
    if interval.is_zero()
        && number
            .split(['e', 'E'])
            .next()
            .is_some_and(|mantissa| mantissa.bytes().any(|byte| matches!(byte, b'1'..=b'9')))
    {
        if seconds.is_sign_negative() {
            return Err("duration must be non-negative".into());
        }
        // Also preserve positive decimal inputs that underflowed during float parsing.
        return Ok(Duration::from_nanos(1));
    }
    Ok(interval)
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
        Ok(Some(Self {
            terminal,
            child_group,
        }))
    }

    fn handle_stop(&self, signal: Signal) -> io::Result<()> {
        if signal == Signal::SIGSTOP {
            // A stopped command still has a deadline. Only relay terminal job-control stops.
            return Ok(());
        }
        // A read may stop the child before hand_over gives it the terminal.
        if matches!(signal, Signal::SIGTTIN | Signal::SIGTTOU)
            && tcgetpgrp(&self.terminal) == Ok(self.child_group)
        {
            return ignore_missing(killpg(self.child_group, Signal::SIGCONT));
        }
        self.restore();
        kill(Pid::this(), Signal::SIGSTOP)?;
        // The shell gives our group ownership on fg and retains ownership on bg.
        if tcgetpgrp(&self.terminal) == Ok(Pid::this()) {
            tcsetpgrp(&self.terminal, self.child_group)?;
        }
        ignore_missing(killpg(self.child_group, Signal::SIGCONT))
    }

    fn restore(&self) {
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

impl Drop for ForegroundTerminal {
    fn drop(&mut self) {
        self.restore();
    }
}

fn ignore_missing(result: nix::Result<()>) -> io::Result<()> {
    match result {
        Ok(()) | Err(Errno::ESRCH) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn signal_process_and_group(pid: Pid, signal: Signal) -> io::Result<()> {
    ignore_missing(kill(pid, signal))?;
    match killpg(pid, signal) {
        #[cfg(target_os = "macos")]
        // Darwin can return EPERM for an exiting leader before waitpid can reap it.
        Err(Errno::EPERM) if nix::unistd::getpgid(Some(pid)) == Err(Errno::ESRCH) => Ok(()),
        result => ignore_missing(result),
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
        if self.foreground {
            return ignore_missing(kill(pid, signal));
        }
        signal_process_and_group(pid, signal)?;
        if !matches!(signal, Signal::SIGKILL | Signal::SIGCONT) {
            signal_process_and_group(pid, Signal::SIGCONT)?;
        }
        Ok(())
    }

    fn monitor(
        &self,
        pid: Pid,
        signals: &mpsc::Receiver<i32>,
        mut until: Option<Instant>,
    ) -> io::Result<u8> {
        let terminal = if self.foreground {
            None
        } else {
            ForegroundTerminal::hand_over(pid)?
        };
        let mut expired = false;
        let mut killed = false;
        let mut awaiting_kill = false;
        loop {
            let state = match waitpid(pid, Some(WaitPidFlag::WNOHANG | WaitPidFlag::WUNTRACED)) {
                Err(Errno::EINTR) => continue,
                other => other?,
            };
            let natural = match state {
                WaitStatus::Exited(_, code) => Some(u8::try_from(code).unwrap_or(125)),
                WaitStatus::Signaled(_, signal, _) => {
                    killed |= signal == Signal::SIGKILL;
                    Some(
                        u8::try_from(signal_number(signal))
                            .unwrap_or(0)
                            .saturating_add(128),
                    )
                }
                WaitStatus::Stopped(_, signal) => {
                    if let Some(terminal) = &terminal {
                        terminal.handle_stop(signal)?;
                    }
                    None
                }
                _ => None,
            };
            if let Some(natural) = natural {
                return Ok(if killed {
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
                None | Some(SIGALRM) => {
                    let sig = if awaiting_kill {
                        Signal::SIGKILL
                    } else {
                        self.signal
                    };
                    self.send(pid, sig)?;
                    killed = sig == Signal::SIGKILL;
                    until = if awaiting_kill {
                        None
                    } else {
                        self.kill_after.map(deadline).transpose()?.flatten()
                    };
                    awaiting_kill = true;
                    expired = true;
                }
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
        let mut signals = Signals::new([SIGALRM, SIGCHLD, SIGHUP, SIGINT, SIGQUIT, SIGTERM])?;
        let selected = signal_number(self.signal);
        if !signal_hook::consts::FORBIDDEN.contains(&selected) {
            signals.add_signal(selected)?;
        }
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
                let status = self.monitor(pid, &receiver, until);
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
