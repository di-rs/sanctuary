use clap::{Parser, ValueEnum};
use cli_schema::Schema;
use std::{
    fs::OpenOptions,
    io::{self, BufRead, Write},
    path::PathBuf,
    process::ExitCode,
    sync::{Arc, atomic::AtomicBool},
};

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum OnError {
    Warn,
    WarnNopipe,
    Exit,
    ExitNopipe,
}

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short, long, help = "Append to each file")]
    append: bool,
    #[arg(short, long, help = "Ignore interrupt signals")]
    ignore_interrupts: bool,
    #[arg(short = 'p', help = "Continue writing when a pipe closes")]
    pipes: bool,
    #[arg(long, require_equals = true, num_args = 0..=1, default_missing_value = "warn-nopipe", help = "Choose how to handle output errors")]
    output_error: Option<OnError>,
    #[arg(
        value_name = "FILE",
        help = "Files to receive the same bytes as standard output"
    )]
    files: Vec<PathBuf>,
}

fn run(args: Args) -> io::Result<ExitCode> {
    if args.ignore_interrupts {
        signal_hook::flag::register(
            signal_hook::consts::SIGINT,
            Arc::new(AtomicBool::new(false)),
        )?;
    }
    let mode = args
        .output_error
        .or_else(|| args.pipes.then_some(OnError::WarnNopipe));
    let mut failed = false;
    let mut outputs: Vec<(PathBuf, Box<dyn Write>)> =
        vec![("standard output".into(), Box::new(io::stdout().lock()))];
    for path in args.files {
        match OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(!args.append)
            .append(args.append)
            .open(&path)
        {
            Ok(file) => outputs.push((path, Box::new(file))),
            Err(error) => {
                eprintln!("tee: {}: {error}", path.display());
                failed = true;
                if matches!(mode, Some(OnError::Exit | OnError::ExitNopipe)) {
                    return Ok(ExitCode::FAILURE);
                }
            }
        }
    }
    let mut input = io::stdin().lock();
    while !outputs.is_empty() {
        let bytes = input.fill_buf()?;
        if bytes.is_empty() {
            break;
        }
        let mut stop = None;
        outputs.retain_mut(|(name, out)| {
            if stop.is_some() {
                return false;
            }
            let Err(error) = out.write_all(bytes).and_then(|()| out.flush()) else {
                return true;
            };
            let broken = error.kind() == io::ErrorKind::BrokenPipe;
            if broken && mode.is_none() {
                stop = Some(ExitCode::from(141));
                return false;
            }
            if broken && matches!(mode, Some(OnError::WarnNopipe | OnError::ExitNopipe)) {
                return false;
            }
            failed = true;
            eprintln!("tee: {}: {error}", name.display());
            if matches!(mode, Some(OnError::Exit | OnError::ExitNopipe)) {
                stop = Some(ExitCode::FAILURE);
            }
            false
        });
        if let Some(code) = stop {
            return Ok(code);
        }
        let len = bytes.len();
        input.consume(len);
    }
    drop(input);
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| run(Args::parse()))
}
