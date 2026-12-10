use clap::Parser;
use cli_schema::Schema;
use cli_tabs::{TabStops, filter_files, spaces};
use std::{path::PathBuf, process::ExitCode};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short,
        long,
        help = "Expand tabs only before the first nonblank on a line"
    )]
    initial: bool,
    #[arg(
        short,
        long,
        default_value = "8",
        value_name = "STOPS",
        help = "Tab width or increasing tab positions, optionally ending in /N or +N"
    )]
    tabs: TabStops,
    #[arg(value_name = "FILE", help = "Input files, with - for standard input")]
    files: Vec<PathBuf>,
}

fn main() -> ExitCode {
    Args::run(|| {
        let args = Args::parse();
        let mut column: usize = 0;
        let mut initial = true;
        filter_files("expand", &args.files, |chunk, out| {
            for &byte in chunk {
                match byte {
                    b'\t' if initial || !args.initial => {
                        let next = args
                            .tabs
                            .next(column)
                            .unwrap_or_else(|| column.saturating_add(1));
                        spaces(out, next.saturating_sub(column))?;
                        column = next;
                    }
                    b'\n' => {
                        out.write_all(b"\n")?;
                        column = 0;
                        initial = true;
                    }
                    _ => {
                        out.write_all(&[byte])?;
                        column = if byte == 8 {
                            column.saturating_sub(1)
                        } else {
                            column.saturating_add(usize::from(byte != 0))
                        };
                        initial &= byte == b' ';
                    }
                }
            }
            Ok(())
        })
    })
}
