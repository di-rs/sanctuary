use clap::Parser;
use cli_schema::Schema;
use cli_tabs::{TabStops, filter_files, spaces};
use std::{
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short, long, help = "Convert blank runs anywhere on the line")]
    all: bool,
    #[arg(
        long,
        help = "Convert only initial blanks, overriding --all and --tabs"
    )]
    first_only: bool,
    #[arg(
        short,
        long,
        value_name = "STOPS",
        help = "Tab width or increasing positions, enabling conversion throughout the line"
    )]
    tabs: Option<TabStops>,
    #[arg(value_name = "FILE", help = "Input files, with - for standard input")]
    files: Vec<PathBuf>,
}

struct Line {
    column: usize,
    pending: usize,
    held_at_stop: bool,
    previous_blank: bool,
    converting: bool,
}

impl Line {
    const fn new() -> Self {
        Self {
            column: 0,
            pending: 0,
            held_at_stop: false,
            previous_blank: true,
            converting: true,
        }
    }

    fn flush(&mut self, out: &mut dyn Write) -> io::Result<()> {
        spaces(out, self.pending)?;
        self.pending = 0;
        self.held_at_stop = false;
        Ok(())
    }

    fn blank(&mut self, byte: u8, stop: usize, out: &mut dyn Write) -> io::Result<()> {
        if self.held_at_stop {
            out.write_all(b"\t")?;
            self.pending = 0;
            self.held_at_stop = false;
        }
        if byte == b'\t' {
            out.write_all(b"\t")?;
            self.column = stop;
            self.pending = 0;
        } else {
            self.pending = self.pending.saturating_add(1);
            self.column = self.column.saturating_add(1);
            if self.column == stop {
                if self.previous_blank {
                    out.write_all(b"\t")?;
                    self.pending = 0;
                } else {
                    self.held_at_stop = true;
                }
            }
        }
        self.previous_blank = true;
        Ok(())
    }

    fn consume(
        &mut self,
        byte: u8,
        tabs: &TabStops,
        all: bool,
        out: &mut dyn Write,
    ) -> io::Result<()> {
        if self.converting && matches!(byte, b' ' | b'\t') {
            if let Some(stop) = tabs.next(self.column) {
                return self.blank(byte, stop, out);
            }
            self.converting = false;
        }
        self.flush(out)?;
        out.write_all(&[byte])?;
        if byte == b'\n' {
            *self = Self::new();
        } else {
            self.converting &= all;
            self.column = if byte == 8 {
                self.column.saturating_sub(1)
            } else {
                self.column.saturating_add(usize::from(byte != 0))
            };
            self.previous_blank = false;
        }
        Ok(())
    }
}

fn main() -> ExitCode {
    Args::run(|| {
        let args = Args::parse();
        let all = !args.first_only && (args.all || args.tabs.is_some());
        let tabs = args.tabs.unwrap_or_default();
        let mut line = Line::new();
        filter_files("unexpand", &args.files, |chunk, out| {
            if chunk.is_empty() {
                return line.flush(out);
            }
            for &byte in chunk {
                line.consume(byte, &tabs, all, out)?;
            }
            Ok(())
        })
    })
}
