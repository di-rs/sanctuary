use clap::Parser;
use cli_schema::Schema;
use std::{
    fs,
    io::{self, Write},
    os::unix::ffi::OsStrExt,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        required = true,
        value_name = "PID",
        help = "Process IDs or /proc/PID paths"
    )]
    processes: Vec<String>,
}
fn run(args: &Args) -> io::Result<ExitCode> {
    let root = cli_proc::root().join("proc");
    let mut output = io::stdout().lock();
    let mut errors = io::stderr().lock();
    let mut status = ExitCode::SUCCESS;
    for arg in &args.processes {
        let token = arg.strip_prefix("/proc/").unwrap_or(arg);
        let Ok(pid) = token.parse::<u32>() else {
            writeln!(errors, "pwdx: invalid process id: {arg}")?;
            return Ok(ExitCode::FAILURE);
        };
        match fs::read_link(root.join(pid.to_string()).join("cwd")) {
            Ok(path) => {
                write!(output, "{arg}: ")?;
                output.write_all(path.as_os_str().as_bytes())?;
                writeln!(output)?;
            }
            Err(error) => {
                let reason = match error.kind() {
                    io::ErrorKind::NotFound => "No such process".to_owned(),
                    io::ErrorKind::PermissionDenied => "Permission denied".to_owned(),
                    _ => error.to_string(),
                };
                writeln!(errors, "{arg}: {reason}")?;
                status = ExitCode::FAILURE;
            }
        }
    }
    Ok(status)
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| run(&Args::parse()))
}
