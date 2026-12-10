use clap::Parser;
use cli_schema::Schema;
use rustix::{
    io::Errno,
    process::{getpriority_process, setpriority_process},
};
use std::{
    ffi::OsString,
    io::{self, Write},
    os::unix::process::CommandExt,
    process::{Command, ExitCode},
};

#[derive(Parser, Schema)]
#[command(version, about, trailing_var_arg = true)]
struct Args {
    #[arg(
        short = 'n',
        long,
        value_name = "N",
        allow_negative_numbers = true,
        help = "Add N to the inherited niceness (default 10)"
    )]
    adjustment: Option<i32>,
    #[arg(value_name = "COMMAND", num_args = 0.., help = "Program to run and its arguments")]
    command: Vec<OsString>,
}

fn run(args: &Args) -> io::Result<ExitCode> {
    let current = getpriority_process(None)?;
    let Some((program, arguments)) = args.command.split_first() else {
        if args.adjustment.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "an adjustment requires a command",
            ));
        }
        writeln!(io::stdout().lock(), "{current}")?;
        return Ok(ExitCode::SUCCESS);
    };
    let priority = current
        .saturating_add(args.adjustment.unwrap_or(10))
        .clamp(-20, 19);
    match setpriority_process(None, priority) {
        Ok(()) => (),
        Err(e @ (Errno::PERM | Errno::ACCESS)) => eprintln!("nice: cannot set niceness: {e}"),
        Err(error) => return Err(error.into()),
    }
    let error = Command::new(program).args(arguments).exec();
    eprintln!("nice: {}: {error}", program.display());
    Ok(ExitCode::from(if error.kind() == io::ErrorKind::NotFound {
        127
    } else {
        126
    }))
}

fn main() -> ExitCode {
    Args::run(|| {
        run(&Args::parse()).unwrap_or_else(|error| {
            eprintln!("nice: {error}");
            ExitCode::from(125)
        })
    })
}
