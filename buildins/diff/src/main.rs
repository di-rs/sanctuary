mod edits;

use clap::Parser;
use cli_schema::Schema;
use edits::{Change, Line};
use std::{
    ffi::OsString,
    fs,
    io::{self, Write},
    ops::Range,
    path::{Path, PathBuf},
    process::ExitCode,
    time::SystemTime,
};

#[derive(Parser, Schema)]
#[command(version, about)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "The options represent independent comparison and display flags"
)]
struct Args {
    #[arg(
        short = 'u',
        long,
        help = "Write a unified diff with three lines of context"
    )]
    unified: bool,
    #[arg(
        short = 'U',
        value_name = "NUM",
        help = "Write a unified diff with NUM context lines"
    )]
    context: Option<usize>,
    #[arg(
        short = 'L',
        long,
        value_name = "LABEL",
        help = "Replace a unified file header, once per file"
    )]
    label: Vec<OsString>,
    #[arg(short = 'q', long, help = "Only report whether files differ")]
    brief: bool,
    #[arg(short = 's', long, help = "Report identical inputs")]
    report_identical_files: bool,
    #[arg(short = 'i', long, help = "Ignore ASCII letter case")]
    ignore_case: bool,
    #[arg(short = 'a', long, help = "Treat binary input as text")]
    text: bool,
    #[arg(short = 'N', long, help = "Treat a missing input as an empty file")]
    new_file: bool,
    #[arg(value_name = "FILE1", help = "Original input, or - for standard input")]
    left: PathBuf,
    #[arg(value_name = "FILE2", help = "Updated input, or - for standard input")]
    right: PathBuf,
}

fn groups(lines: &[Line<'_>], context: usize) -> Vec<Range<usize>> {
    let mut ranges: Vec<Range<usize>> = Vec::new();
    for (index, line) in lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.change != Change::Same)
    {
        let _ = line;
        let start = index.saturating_sub(context);
        let end = index
            .saturating_add(context)
            .saturating_add(1)
            .min(lines.len());
        if let Some(previous) = ranges.last_mut().filter(|r| start <= r.end) {
            previous.end = end;
        } else {
            ranges.push(start..end);
        }
    }
    ranges
}

fn bounds(start: usize, count: usize, unified: bool) -> String {
    match count {
        0 if unified => format!("{start},0"),
        0 => start.to_string(),
        1 => start.saturating_add(1).to_string(),
        _ => format!(
            "{},{}",
            start.saturating_add(1),
            if unified {
                count
            } else {
                start.saturating_add(count)
            }
        ),
    }
}

fn line(out: &mut impl Write, prefix: &[u8], text: &[u8]) -> io::Result<()> {
    out.write_all(prefix)?;
    out.write_all(text)?;
    if !text.ends_with(b"\n") {
        out.write_all(b"\n\\ No newline at end of file\n")?;
    }
    Ok(())
}

fn display(
    lines: &[Line<'_>],
    unified: bool,
    context: usize,
    out: &mut impl Write,
) -> io::Result<()> {
    for range in groups(lines, context) {
        let Some(section) = lines.get(range) else {
            continue;
        };
        let Some(first) = section.first() else {
            continue;
        };
        let old = section.iter().filter(|l| l.change != Change::Add).count();
        let new = section
            .iter()
            .filter(|l| l.change != Change::Remove)
            .count();
        let a = bounds(first.old, old, unified);
        let b = bounds(first.new, new, unified);
        if unified {
            writeln!(out, "@@ -{a} +{b} @@")?;
            for one in section {
                line(
                    out,
                    match one.change {
                        Change::Same => b" ",
                        Change::Remove => b"-",
                        Change::Add => b"+",
                    },
                    one.text,
                )?;
            }
        } else {
            let change = if old == 0 {
                'a'
            } else if new == 0 {
                'd'
            } else {
                'c'
            };
            writeln!(out, "{a}{change}{b}")?;
            for one in section.iter().filter(|l| l.change == Change::Remove) {
                line(out, b"< ", one.text)?;
            }
            if old != 0 && new != 0 {
                out.write_all(b"---\n")?;
            }
            for one in section.iter().filter(|l| l.change == Change::Add) {
                line(out, b"> ", one.text)?;
            }
        }
    }
    Ok(())
}

impl Args {
    fn read(&self, path: &PathBuf) -> io::Result<Vec<u8>> {
        let mut data = Vec::new();
        let result = cli_input::for_each(std::slice::from_ref(path), |input| {
            input.read_to_end(&mut data).map(|_| ())
        });
        match result {
            Ok(()) => Ok(data),
            Err(e) if self.new_file && e.kind() == io::ErrorKind::NotFound => Ok(data),
            Err(e) => Err(e),
        }
    }

    fn header(&self, path: &Path, index: usize, out: &mut impl Write) -> io::Result<()> {
        if let Some(label) = self.label.get(index) {
            out.write_all(label.as_encoded_bytes())?;
            out.write_all(b"\n")
        } else {
            let modified = if path == Path::new("-") {
                SystemTime::now()
            } else {
                fs::metadata(path)
                    .and_then(|m| m.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH)
            };
            let time: chrono::DateTime<chrono::Local> = modified.into();
            out.write_all(path.as_os_str().as_encoded_bytes())?;
            writeln!(out, "\t{}", time.format("%Y-%m-%d %H:%M:%S%.9f %z"))
        }
    }

    fn diff(&self) -> io::Result<u8> {
        if self.label.len() > 2 {
            return Err(io::Error::other("at most two labels are supported"));
        }
        let left = self.read(&self.left)?;
        let right = if self.left == Path::new("-") && self.right == Path::new("-") {
            left.clone()
        } else {
            self.read(&self.right)?
        };
        let equal = |a: &[u8], b: &[u8]| {
            if self.ignore_case {
                a.eq_ignore_ascii_case(b)
            } else {
                a == b
            }
        };
        let mut out = io::BufWriter::new(io::stdout().lock());
        if equal(&left, &right) {
            if self.report_identical_files {
                writeln!(
                    out,
                    "Files {} and {} are identical",
                    self.left.display(),
                    self.right.display()
                )?;
            }
            out.flush()?;
            return Ok(0);
        }
        if self.brief || (!self.text && (left.contains(&0) || right.contains(&0))) {
            let label = if self.brief { "Files" } else { "Binary files" };
            writeln!(
                out,
                "{label} {} and {} differ",
                self.left.display(),
                self.right.display()
            )?;
        } else {
            let a: Vec<_> = left.split_inclusive(|b| *b == b'\n').collect();
            let b: Vec<_> = right.split_inclusive(|b| *b == b'\n').collect();
            let unified = self.unified || self.context.is_some();
            if unified {
                out.write_all(b"--- ")?;
                self.header(&self.left, 0, &mut out)?;
                out.write_all(b"+++ ")?;
                self.header(&self.right, 1, &mut out)?;
            }
            display(
                &edits::compare(&a, &b, equal),
                unified,
                if unified {
                    self.context.unwrap_or(3)
                } else {
                    0
                },
                &mut out,
            )?;
        }
        out.flush()?;
        Ok(1)
    }
}

fn main() -> ExitCode {
    Args::run(|| match Args::parse().diff() {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("diff: {error}");
            ExitCode::from(2)
        }
    })
}
