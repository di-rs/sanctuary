use clap::{CommandFactory, Parser, ValueEnum};
use cli_schema::Schema;
use std::{
    ffi::OsString,
    io::{self, Write},
    num::NonZeroUsize,
    path::PathBuf,
    process::ExitCode,
};

#[derive(Clone, Copy, ValueEnum)]
enum Style {
    A,
    T,
    N,
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Ln,
    Rn,
    Rz,
}

#[derive(Parser, Schema)]
#[command(version, about, disable_help_flag = true)]
struct Args {
    #[arg(long, action = clap::ArgAction::Help, help = "Print help")]
    help: Option<bool>,
    #[arg(
        short = 'b',
        long,
        value_enum,
        default_value = "t",
        help = "Number body lines: all, nonempty, or none (a, t, n)"
    )]
    body_numbering: Style,
    #[arg(
        short = 'h',
        long,
        value_enum,
        default_value = "n",
        help = "Number header lines (a, t, n)"
    )]
    header_numbering: Style,
    #[arg(
        short = 'f',
        long,
        value_enum,
        default_value = "n",
        help = "Number footer lines (a, t, n)"
    )]
    footer_numbering: Style,
    #[arg(
        short = 'n',
        long,
        value_enum,
        default_value = "rn",
        help = "Align numbers left, right, or zero-padded right (ln, rn, rz)"
    )]
    number_format: Format,
    #[arg(
        short = 'w',
        long,
        default_value = "6",
        help = "Minimum number field width"
    )]
    number_width: NonZeroUsize,
    #[arg(
        short = 's',
        long,
        default_value = "\t",
        help = "Separate the number and line with STRING"
    )]
    number_separator: OsString,
    #[arg(
        short = 'v',
        long,
        allow_hyphen_values = true,
        default_value = "1",
        help = "First line number"
    )]
    starting_line_number: i64,
    #[arg(
        short = 'i',
        long,
        allow_hyphen_values = true,
        default_value = "1",
        help = "Amount to add after each numbered line"
    )]
    line_increment: i64,
    #[arg(
        short = 'l',
        long,
        default_value = "1",
        help = "Number the last of each group of this many consecutive blank lines with style a"
    )]
    join_blank_lines: NonZeroUsize,
    #[arg(short = 'p', long, help = "Continue numbering across page boundaries")]
    no_renumber: bool,
    #[arg(
        value_name = "FILE",
        help = "Files to read in order, or - for standard input"
    )]
    files: Vec<PathBuf>,
}

struct Page {
    next: i64,
    style: Style,
    blanks: usize,
}

impl Args {
    fn line(&self, line: &[u8], page: &mut Page, out: &mut impl Write) -> io::Result<()> {
        let section = match line {
            b"\\:\\:\\:" => Some(self.header_numbering),
            b"\\:\\:" => Some(self.body_numbering),
            b"\\:" => Some(self.footer_numbering),
            _ => None,
        };
        if let Some(style) = section {
            if !self.no_renumber {
                page.next = self.starting_line_number;
            }
            page.style = style;
            page.blanks = 0;
            return out.write_all(b"\n");
        }
        let number = match page.style {
            Style::A if line.is_empty() => {
                page.blanks = page.blanks.saturating_add(1);
                if page.blanks == self.join_blank_lines.get() {
                    page.blanks = 0;
                    true
                } else {
                    false
                }
            }
            Style::A => {
                page.blanks = 0;
                true
            }
            Style::T => !line.is_empty(),
            Style::N => false,
        };
        let width = self.number_width.get();
        let separator = self.number_separator.as_encoded_bytes();
        if number {
            let value = page.next;
            match self.number_format {
                Format::Ln => write!(out, "{value:<width$}")?,
                Format::Rn => write!(out, "{value:>width$}")?,
                Format::Rz => write!(out, "{value:0width$}")?,
            }
            out.write_all(separator)?;
            page.next = value
                .checked_add(self.line_increment)
                .ok_or_else(|| io::Error::other("line number overflow"))?;
        } else {
            write!(
                out,
                "{:width$}",
                "",
                width = width.saturating_add(separator.len())
            )?;
        }
        out.write_all(line)?;
        out.write_all(b"\n")
    }
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        if std::env::args_os().skip(1).eq(["-h"]) {
            Args::command().print_help()?;
            return Ok(ExitCode::SUCCESS);
        }
        let args = Args::parse();
        let mut page = Page {
            next: args.starting_line_number,
            style: args.body_numbering,
            blanks: 0,
        };
        let mut out = io::BufWriter::new(io::stdout().lock());
        cli_input::for_each(&args.files, |input| {
            let mut line = Vec::new();
            while input.read_until(b'\n', &mut line)? != 0 {
                args.line(
                    line.strip_suffix(b"\n").unwrap_or(&line),
                    &mut page,
                    &mut out,
                )?;
                line.clear();
            }
            Ok(())
        })?;
        out.flush()?;
        Ok(ExitCode::SUCCESS)
    })
}
