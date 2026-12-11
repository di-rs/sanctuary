use clap::Parser;
use cli_schema::Schema;
use regex::bytes::RegexBuilder;
use std::{
    io::{self, Write},
    os::unix::ffi::OsStrExt,
    process::{self, ExitCode},
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[command(flatten)]
    pattern: Pattern,
    #[command(flatten)]
    display: Display,
    #[arg(
        short = 'P',
        long = "parent",
        value_delimiter = ',',
        help = "Match a parent PID"
    )]
    parents: Vec<u32>,
    #[arg(
        short = 'r',
        long = "runstates",
        value_delimiter = ',',
        help = "Match a Linux process state"
    )]
    states: Vec<char>,
    #[arg(
        short = 'n',
        long,
        conflicts_with = "oldest",
        help = "Return only the most recently started match"
    )]
    newest: bool,
    #[arg(short = 'o', long, help = "Return only the earliest match")]
    oldest: bool,
}
#[derive(clap::Args)]
struct Pattern {
    #[arg(short = 'f', long, help = "Match the complete command line")]
    full: bool,
    #[arg(short = 'i', long = "ignore-case", help = "Ignore ASCII letter case")]
    ignore_case: bool,
    #[arg(short = 'x', long, help = "Require a complete match")]
    exact: bool,
    #[arg(value_name = "PATTERN", help = "Extended regular expression")]
    expression: Option<String>,
}
#[derive(clap::Args)]
struct Display {
    #[arg(
        short = 'v',
        long = "inverse",
        help = "Select processes that do not match"
    )]
    inverse: bool,
    #[arg(short = 'c', long, help = "Print the number of rows")]
    count: bool,
    #[arg(
        short = 'l',
        long = "list-name",
        help = "Show the process name with each PID"
    )]
    list_name: bool,
    #[arg(short='a',long="list-full",action=clap::ArgAction::Count,help="Show the command line with each PID")]
    list_full: u8,
    #[arg(
        short = 'd',
        long = "delimiter",
        default_value = "\n",
        help = "Separate rows with this string"
    )]
    delimiter: String,
}

fn run(args: &Args) -> io::Result<ExitCode> {
    if args.pattern.expression.is_none() && args.parents.is_empty() && args.states.is_empty() {
        eprintln!("pgrep: a pattern or process selector is required");
        return Ok(ExitCode::from(2));
    }
    let pattern = args.pattern.expression.as_deref().unwrap_or("");
    let wrapped = if args.pattern.exact {
        format!("^(?:{pattern})$")
    } else {
        String::from(pattern)
    };
    let Ok(regex) = RegexBuilder::new(&wrapped)
        .unicode(false)
        .case_insensitive(args.pattern.ignore_case)
        .build()
    else {
        eprintln!("pgrep: invalid regular expression");
        return Ok(ExitCode::from(2));
    };
    let root = cli_proc::root();
    let mut rows = Vec::new();
    for proc in cli_proc::processes(&root)? {
        if proc.pid == process::id() {
            continue;
        }
        let command_line = proc
            .arguments
            .iter()
            .map(|s| s.as_bytes())
            .collect::<Vec<_>>()
            .join(&b' ');
        let selected = regex.is_match(if args.pattern.full {
            &command_line
        } else {
            proc.name.as_bytes()
        }) && (args.parents.is_empty() || args.parents.contains(&proc.parent))
            && (args.states.is_empty() || args.states.contains(&char::from(proc.state)));
        if selected == args.display.inverse {
            continue;
        }
        rows.push((proc, command_line));
    }
    if args.newest || args.oldest {
        rows.sort_unstable_by_key(|(p, _)| (p.start_ticks, p.pid));
        if args.newest {
            rows.reverse();
        }
        rows.truncate(1);
    }
    let mut out = io::stdout().lock();
    if args.display.count {
        writeln!(out, "{}", rows.len())?;
    } else {
        for (i, (p, command_line)) in rows.iter().enumerate() {
            if i != 0 {
                out.write_all(args.display.delimiter.as_bytes())?;
            }
            write!(out, "{}", p.pid)?;
            if args.display.list_full > 0 || args.display.list_name {
                out.write_all(b" ")?;
                out.write_all(if args.display.list_full > 0 && !command_line.is_empty() {
                    command_line
                } else {
                    p.name.as_bytes()
                })?;
            }
        }
        if !rows.is_empty() {
            writeln!(out)?;
        }
    }
    Ok(if rows.is_empty() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| run(&Args::parse()))
}
