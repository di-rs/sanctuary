use chrono::{
    DateTime, Local,
    format::{Item, StrftimeItems},
};
use clap::{CommandFactory, Parser};
use cli_schema::Schema;
use std::{
    ffi::OsString,
    io::{self, BufRead, Read, Write},
    num::NonZeroU32,
    path::{Path, PathBuf},
    process::ExitCode,
    time::SystemTime,
};

#[derive(Parser, Schema)]
#[command(version, about, disable_help_flag = true)]
struct Args {
    #[arg(long, action = clap::ArgAction::Help, help = "Print help")]
    help: Option<bool>,
    #[arg(
        short = 'l',
        long,
        default_value = "66",
        help = "Set page length in lines"
    )]
    length: NonZeroU32,
    #[arg(
        short = 'w',
        long,
        default_value = "72",
        help = "Set the page header width"
    )]
    width: NonZeroU32,
    #[arg(
        short = 'h',
        long,
        help = "Use TEXT as the page heading",
        value_name = "TEXT"
    )]
    header: Option<OsString>,
    #[arg(
        short = 'D',
        long,
        default_value = "%Y-%m-%d %H:%M",
        help = "Format the header timestamp"
    )]
    date_format: String,
    #[command(flatten)]
    pagination: Pagination,
    #[arg(
        short = 'o',
        long = "indent",
        default_value_t = 0,
        help = "Indent printed lines with spaces"
    )]
    indent: u32,
    #[arg(
        short = 'n',
        long = "number-lines",
        help = "Number lines in a five-character field"
    )]
    numbered: bool,
    #[arg(
        short = 'N',
        long = "first-line-number",
        default_value = "1",
        help = "Set the first line number"
    )]
    first: u32,
    #[arg(
        value_name = "FILE",
        help = "Read each file, or standard input when omitted or named -"
    )]
    files: Vec<PathBuf>,
}

#[derive(clap::Args)]
struct Pagination {
    #[arg(
        short = 't',
        long,
        overrides_with = "remove_breaks",
        help = "Omit page headers and trailers"
    )]
    omit_header: bool,
    #[arg(
        short = 'T',
        long = "omit-pagination",
        overrides_with = "omit_header",
        help = "Omit headers, trailers and input form feeds"
    )]
    remove_breaks: bool,
    #[arg(
        short = 'F',
        short_alias = 'f',
        long,
        help = "End printed pages with a form feed"
    )]
    form_feed: bool,
}

fn repeat(out: &mut impl Write, byte: u8, count: u64) -> io::Result<()> {
    if count > 0 {
        io::copy(&mut io::repeat(byte).take(count), out)?;
    }
    Ok(())
}

struct Page<'a> {
    args: &'a Args,
    title: &'a [u8],
    stamp: String,
    capacity: u32,
    headers: bool,
    used: u32,
    number: u64,
    line: u64,
    full: bool,
}

impl Page<'_> {
    fn header(&self, out: &mut impl Write) -> io::Result<()> {
        if self.headers && self.used == 0 {
            let page = format!("Page {}", self.number);
            let occupied = self
                .stamp
                .len()
                .saturating_add(self.title.len())
                .saturating_add(page.len());
            let width = usize::try_from(self.args.width.get()).unwrap_or(usize::MAX);
            let gap = width.saturating_sub(occupied).max(2);
            repeat(out, b' ', u64::from(self.args.indent))?;
            out.write_all(b"\n\n")?;
            repeat(out, b' ', u64::from(self.args.indent))?;
            out.write_all(self.stamp.as_bytes())?;
            repeat(out, b' ', u64::try_from(gap / 2).unwrap_or(u64::MAX))?;
            out.write_all(self.title)?;
            repeat(
                out,
                b' ',
                u64::try_from(gap.div_ceil(2)).unwrap_or(u64::MAX),
            )?;
            writeln!(out, "{page}\n\n")?;
        }
        Ok(())
    }

    fn finish(&mut self, out: &mut impl Write, forced: bool) -> io::Result<()> {
        if forced && self.full {
            self.full = false;
            return Ok(());
        }
        if self.headers {
            self.header(out)?;
            if self.args.pagination.form_feed {
                if self.used == 0 {
                    out.write_all(b"\n")?;
                }
                out.write_all(b"\x0c")?;
            } else {
                let padding = self
                    .args
                    .length
                    .get()
                    .saturating_sub(5)
                    .saturating_sub(self.used);
                repeat(out, b'\n', u64::from(padding))?;
            }
        } else if forced && (!self.args.pagination.remove_breaks || self.args.length.get() <= 10) {
            out.write_all(b"\x0c")?;
        }
        self.full = !forced && self.used == self.capacity;
        self.used = 0;
        self.number = self.number.saturating_add(1);
        Ok(())
    }

    fn row(&mut self, out: &mut impl Write, bytes: &[u8], newline: bool) -> io::Result<()> {
        self.header(out)?;
        repeat(out, b' ', u64::from(self.args.indent))?;
        if self.args.numbered {
            if self.line >= 100_000 {
                write!(out, "{:05}\t", self.line % 100_000)?;
            } else {
                write!(out, "{:5}\t", self.line)?;
            }
        }
        self.line = self.line.saturating_add(1);
        out.write_all(bytes)?;
        out.write_all(b"\n")?;
        self.used = self.used.saturating_add(1);
        self.full = false;
        if self.used == self.capacity && newline {
            self.finish(out, false)?;
        }
        Ok(())
    }

    fn print(&mut self, reader: &mut dyn BufRead, out: &mut impl Write) -> io::Result<()> {
        let mut record = Vec::new();
        while reader.read_until(b'\n', &mut record)? > 0 {
            let mut rest = record.strip_suffix(b"\n").unwrap_or(&record);
            let mut at_break = false;
            while let Some(index) = rest.iter().position(|&byte| byte == 12) {
                let (part, next) = rest.split_at(index);
                if !part.is_empty() {
                    self.row(out, part, false)?;
                }
                self.finish(out, true)?;
                rest = next.get(1..).unwrap_or_default();
                at_break = true;
            }
            if !rest.is_empty() || !at_break {
                self.row(out, rest, true)?;
            }
            record.clear();
        }
        if self.used > 0 {
            self.finish(out, false)?;
        }
        Ok(())
    }
}

fn run(args: &Args) -> io::Result<ExitCode> {
    if StrftimeItems::new(&args.date_format).any(|item| item == Item::Error) {
        return Err(io::Error::other("invalid date format"));
    }
    let now = SystemTime::now();
    let mut failed = false;
    let mut out = io::BufWriter::new(io::stdout().lock());
    for (name, input) in cli_input::named_inputs(&args.files) {
        let path = name.filter(|p| *p != Path::new("-"));
        let title = args
            .header
            .as_deref()
            .or_else(|| path.map(Path::as_os_str))
            .unwrap_or_default();
        let mut reader = match input {
            Ok(reader) => reader,
            Err(error) => {
                eprintln!(
                    "pr: {}: {error}",
                    path.unwrap_or_else(|| Path::new("-")).display()
                );
                failed = true;
                continue;
            }
        };
        let headers = !args.pagination.omit_header
            && !args.pagination.remove_breaks
            && args.length.get() > 10;
        let modified = if headers {
            path.map(|p| p.metadata()?.modified())
                .transpose()?
                .unwrap_or(now)
        } else {
            now
        };
        Page {
            args,
            title: title.as_encoded_bytes(),
            stamp: DateTime::<Local>::from(modified)
                .format(&args.date_format)
                .to_string(),
            capacity: if headers {
                args.length.get().saturating_sub(10)
            } else {
                args.length.get()
            },
            headers,
            used: 0,
            number: 1,
            line: u64::from(args.first),
            full: false,
        }
        .print(&mut *reader, &mut out)?;
    }
    out.flush()?;
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        if std::env::args_os().skip(1).eq(["-h"]) {
            Args::command().print_help()?;
            return Ok(ExitCode::SUCCESS);
        }
        run(&Args::parse())
    })
}
