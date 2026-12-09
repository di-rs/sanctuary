use clap::Parser;
use cli_schema::Schema;
use std::{
    io::{self, Write},
    num::NonZeroUsize,
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short, long, default_value = "80", help = "Maximum line width")]
    width: NonZeroUsize,
    #[arg(short, long, help = "Measure bytes instead of terminal columns")]
    bytes: bool,
    #[arg(short = 's', long, help = "Wrap at the last available space or tab")]
    spaces: bool,
    #[arg(
        value_name = "FILE",
        help = "Files to read in order, or - for standard input"
    )]
    files: Vec<PathBuf>,
}

impl Args {
    const fn advance(&self, column: usize, byte: u8) -> usize {
        if !self.bytes {
            match byte {
                0 => return column,
                b'\r' => return 0,
                8 => return column.saturating_sub(1),
                b'\t' => return (column | 7).saturating_add(1),
                _ => {}
            }
        }
        column.saturating_add(1)
    }

    fn line(&self, line: &[u8], out: &mut impl Write) -> io::Result<()> {
        let mut remaining = line;
        while !remaining.is_empty() {
            let mut column = 0;
            let mut blank = None;
            let mut split = None;
            for (index, &byte) in remaining.iter().enumerate() {
                column = self.advance(column, byte);
                if index != 0 && column > self.width.get() {
                    split = Some(blank.unwrap_or(index));
                    break;
                }
                if self.spaces && matches!(byte, b' ' | b'\t') {
                    blank = Some(index.saturating_add(1));
                }
            }
            if let Some(index) = split {
                let (prefix, suffix) = remaining.split_at(index);
                out.write_all(prefix)?;
                out.write_all(b"\n")?;
                remaining = suffix;
            } else {
                out.write_all(remaining)?;
                break;
            }
        }
        Ok(())
    }
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let mut out = io::BufWriter::new(io::stdout().lock());
        cli_input::for_each(&args.files, |input| {
            let mut line = Vec::new();
            while input.read_until(b'\n', &mut line)? != 0 {
                let content = line.strip_suffix(b"\n").unwrap_or(&line);
                args.line(content, &mut out)?;
                if content.len() != line.len() {
                    out.write_all(b"\n")?;
                }
                line.clear();
            }
            Ok(())
        })?;
        out.flush()?;
        Ok(ExitCode::SUCCESS)
    })
}
