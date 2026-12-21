use clap::Parser;
use cli_schema::Schema;
use rustix::process::{getpgrp, getpid, ioctl_tiocsctty, setsid};
use std::{
    ffi::OsString,
    io,
    os::unix::process::{CommandExt, ExitStatusExt},
    process::{Command, ExitCode},
};

#[derive(Parser, Schema)]
#[command(version, about, trailing_var_arg = true)]
struct Args {
    #[arg(
        short = 'f',
        long,
        help = "Always start the program in a child process"
    )]
    fork: bool,
    #[arg(
        short = 'w',
        long,
        help = "Wait for a forked program and return its status"
    )]
    wait: bool,
    #[arg(
        short = 'c',
        long,
        help = "Set the controlling terminal to standard input"
    )]
    ctty: bool,
    #[arg(value_name="COMMAND",required=true,num_args=1..,help="Program to run followed by its arguments")]
    command: Vec<OsString>,
}

fn run(args: &Args) -> io::Result<u8> {
    if args.fork || getpgrp() == getpid() {
        let mut command = Command::new(std::env::current_exe()?);
        // Shish selects the embedded utility by argv[0] on each launch.
        if let Some(argv0) = std::env::args_os().next() {
            command.arg0(argv0);
        }
        if args.ctty {
            command.arg("--ctty");
        }
        let mut child = command.arg("--").args(&args.command).spawn()?;
        if !args.wait {
            return Ok(0);
        }
        let status = child.wait()?;
        return Ok(u8::try_from(
            status
                .code()
                .or_else(|| status.signal().map(|s| 128i32.saturating_add(s)))
                .unwrap_or(1),
        )
        .unwrap_or(1));
    }
    setsid()?;
    if args.ctty {
        ioctl_tiocsctty(io::stdin())?;
    }
    let (program, arguments) = args
        .command
        .split_first()
        .ok_or_else(|| io::Error::other("missing command"))?;
    let err = Command::new(program).args(arguments).exec();
    eprintln!("setsid: {}: {err}", program.to_string_lossy());
    Ok(if err.kind() == io::ErrorKind::NotFound {
        127
    } else {
        126
    })
}

fn main() -> ExitCode {
    Args::run(|| match run(&Args::parse()) {
        Ok(status) => ExitCode::from(status),
        Err(err) => {
            eprintln!("setsid: {err}");
            ExitCode::FAILURE
        }
    })
}
