use clap::Parser;
use cli_schema::Schema;
use std::{process::ExitCode, thread, time::Duration};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        required = true,
        value_name = "NUMBER[SUFFIX]",
        help = "Nonnegative duration in s, m, h or d; the default unit is seconds"
    )]
    durations: Vec<String>,
}

fn seconds(value: &str) -> Option<f64> {
    let (number, factor) = match value.as_bytes().last() {
        Some(b's') => (value.strip_suffix('s')?, 1.0),
        Some(b'm') => (value.strip_suffix('m')?, 60.0),
        Some(b'h') => (value.strip_suffix('h')?, 3600.0),
        Some(b'd') => (value.strip_suffix('d')?, 86400.0),
        _ => (value, 1.0),
    };
    number
        .parse::<f64>()
        .ok()
        .filter(|n| *n >= 0.0)
        .map(|n| n * factor)
}

fn main() -> ExitCode {
    Args::run(|| {
        let args = Args::parse();
        let mut total = 0.0;
        for operand in args.durations {
            let Some(duration) = seconds(&operand) else {
                eprintln!("sleep: invalid duration {operand:?}");
                return ExitCode::FAILURE;
            };
            total += duration;
        }
        if total.is_infinite() {
            loop {
                thread::park();
            }
        }
        let Ok(duration) = Duration::try_from_secs_f64(total) else {
            eprintln!("sleep: duration exceeds the supported range");
            return ExitCode::FAILURE;
        };
        thread::sleep(duration);
        ExitCode::SUCCESS
    })
}
