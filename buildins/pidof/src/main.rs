use clap::Parser;
use cli_schema::Schema;
use std::{
    collections::BTreeSet,
    ffi::{OsStr, OsString},
    io::{self, Write},
    os::unix::ffi::OsStrExt,
    path::Path,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short = 's', long, help = "Print one PID for each program")]
    single_shot: bool,
    #[arg(short = 'q', long, help = "Only report existence through exit status")]
    quiet: bool,
    #[arg(short = 'x', long, help = "Include interpreted script names")]
    scripts: bool,
    #[arg(
        short = 'o',
        long = "omit-pid",
        value_delimiter = ',',
        value_name = "PID",
        help = "Omit PIDs or %PPID"
    )]
    omit: Vec<String>,
    #[arg(
        short = 'S',
        long = "separator",
        default_value = " ",
        value_name = "TEXT",
        help = "Separate PIDs with TEXT"
    )]
    separator: OsString,
    #[arg(value_name = "PROGRAM", help = "Program names or executable paths")]
    names: Vec<OsString>,
}
fn same(asked: &OsStr, actual: &OsStr) -> bool {
    asked == actual
        || (!asked.as_bytes().contains(&b'/') && Path::new(actual).file_name() == Some(asked))
}
fn matches(proc: &cli_proc::Process, name: &OsStr, scripts: bool) -> bool {
    proc.state != b'Z'
        && (proc.arguments.first().is_some_and(|cmd| same(name, cmd))
            || proc
                .executable
                .as_ref()
                .is_some_and(|p| same(name, p.as_os_str()))
            || (scripts
                && proc.arguments.get(1).is_some_and(|arg| {
                    let interpreter = proc
                        .arguments
                        .first()
                        .and_then(|path| Path::new(path).file_name())
                        .map(OsStr::as_bytes);
                    same(name, arg)
                        && (Path::new(arg).file_name() == Some(proc.name.as_os_str())
                            || matches!(
                                interpreter,
                                Some(
                                    b"sh"
                                        | b"ash"
                                        | b"dash"
                                        | b"bash"
                                        | b"zsh"
                                        | b"ksh"
                                        | b"perl"
                                        | b"python"
                                        | b"python3"
                                        | b"ruby"
                                        | b"node"
                                        | b"awk"
                                )
                            ))
                })))
}
fn run(args: &Args) -> io::Result<ExitCode> {
    let root = cli_proc::root();
    let mut omitted = BTreeSet::new();
    for value in &args.omit {
        let n = if value == "%PPID" {
            cli_proc::read(&root, "self/status")?
                .lines()
                .find_map(|s| s.strip_prefix("PPid:"))
                .and_then(|s| s.trim().parse::<u32>().ok())
        } else {
            value.parse().ok()
        };
        omitted.insert(n.ok_or_else(|| io::Error::other("invalid omitted PID"))?);
    }
    let processes = cli_proc::processes(&root)?;
    let mut ids = Vec::new();
    for name in &args.names {
        for proc in processes
            .iter()
            .rev()
            .filter(|p| !omitted.contains(&p.pid) && matches(p, name, args.scripts))
        {
            if !ids.contains(&proc.pid) {
                ids.push(proc.pid);
            }
            if args.single_shot {
                break;
            }
        }
    }
    if ids.is_empty() {
        return Ok(ExitCode::FAILURE);
    }
    if !args.quiet {
        let mut out = io::stdout().lock();
        for (i, pid) in ids.into_iter().enumerate() {
            if i != 0 {
                out.write_all(args.separator.as_bytes())?;
            }
            write!(out, "{pid}")?;
        }
        writeln!(out)?;
    }
    Ok(ExitCode::SUCCESS)
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| run(&Args::parse()))
}
