use clap::Parser;
use cli_env_output::EnvironmentListing;
use cli_schema::Schema;
use std::{
    env,
    ffi::{OsStr, OsString},
    io::{self, Write},
    os::unix::{ffi::OsStrExt, process::CommandExt},
    path::PathBuf,
    process::{Command, ExitCode},
};

#[derive(Parser, Schema)]
#[command(version, about, trailing_var_arg = true)]
struct Args {
    #[arg(short = 'i', long, help = "Start with an empty environment")]
    ignore_environment: bool,
    #[arg(
        short = 'u',
        long,
        value_name = "NAME",
        help = "Remove a variable before assignments"
    )]
    unset: Vec<OsString>,
    #[arg(
        short = 'C',
        long,
        value_name = "DIR",
        help = "Change working directory"
    )]
    chdir: Option<PathBuf>,
    #[arg(short = '0', long, help = "Terminate printed records with NUL")]
    null: bool,
    #[arg(value_name = "NAME=VALUE|COMMAND", num_args = 0.., help = "Assignments, then an optional command and its arguments")]
    operands: Vec<OsString>,
}

fn execute(args: Args) -> io::Result<ExitCode> {
    let mut operands = args.operands.iter().peekable();
    let clear = operands.next_if(|v| *v == "-").is_some() || args.ignore_environment;
    let mut variables = if clear {
        Vec::new()
    } else {
        env::vars_os().collect()
    };
    for name in args.unset {
        if name.as_bytes().contains(&b'=') {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("invalid variable name: {}", name.display()),
            ));
        }
        variables.retain(|(key, _)| *key != name);
    }
    while let Some((name, value)) = operands.peek().and_then(|operand| {
        let mut pair = operand.as_bytes().splitn(2, |&byte| byte == b'=');
        Some((
            OsStr::from_bytes(pair.next()?),
            OsStr::from_bytes(pair.next()?),
        ))
    }) {
        operands.next();
        if let Some((_, old)) = variables.iter_mut().find(|(key, _)| key == name) {
            value.clone_into(old);
        } else {
            variables.push((name.to_owned(), value.to_owned()));
        }
    }
    if let Some(dir) = args.chdir {
        env::set_current_dir(&dir)
            .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", dir.display())))?;
    }
    if let Some(program) = operands.next() {
        if args.null {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "--null cannot be combined with a command",
            ));
        }
        let error = Command::new(program)
            .env_clear()
            .envs(variables)
            .args(operands)
            .exec();
        eprintln!("env: {}: {error}", program.display());
        return Ok(ExitCode::from(if error.kind() == io::ErrorKind::NotFound {
            127
        } else {
            126
        }));
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    let listing = EnvironmentListing::from_environment(args.null);
    for (name, value) in variables {
        listing.write_record(&mut out, name.as_bytes(), value.as_bytes())?;
    }
    out.flush()?;
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    Args::run(|| {
        execute(Args::parse()).unwrap_or_else(|error| {
            eprintln!("env: {error}");
            ExitCode::from(125)
        })
    })
}
