use clap::Parser;
use cli_schema::Schema;
use std::{
    env,
    io::{self, Write},
    num::NonZeroUsize,
    path::PathBuf,
    process::ExitCode,
};
use unicode_width::UnicodeWidthStr;

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short = 't', long, help = "Align input fields as a table")]
    table: bool,
    #[arg(
        short = 's',
        long = "separator",
        value_name = "CHARS",
        help = "Split table rows at any of these characters"
    )]
    separator: Option<String>,
    #[arg(
        short = 'o',
        long = "output-separator",
        default_value = "  ",
        help = "Place this separator between table columns"
    )]
    output_separator: String,
    #[arg(short = 'x', long, help = "Fill rows from left to right")]
    fillrows: bool,
    #[arg(
        short = 'c',
        long = "output-width",
        value_name = "COLUMNS",
        help = "Set available column width (default COLUMNS or 80)"
    )]
    columns: Option<NonZeroUsize>,
    #[arg(value_name = "FILE", help = "Files to read in order, or - for stdin")]
    files: Vec<PathBuf>,
}

fn table(
    rows: &[String],
    separator: Option<&str>,
    out_sep: &str,
    out: &mut impl Write,
) -> io::Result<()> {
    let fields: Vec<Vec<&str>> = rows
        .iter()
        .map(|row| {
            separator.map_or_else(
                || row.split_whitespace().collect(),
                |chars| row.split(|c| chars.contains(c)).collect(),
            )
        })
        .collect();
    let mut widths = Vec::new();
    for row in &fields {
        if widths.len() < row.len() {
            widths.resize(row.len(), 0);
        }
        for (&field, width) in row.iter().zip(&mut widths) {
            *width = (*width).max(field.width());
        }
    }
    for row in fields {
        let mut cells = row.iter().zip(&widths).peekable();
        while let Some((&field, &width)) = cells.next() {
            out.write_all(field.as_bytes())?;
            if cells.peek().is_some() {
                write!(
                    out,
                    "{:pad$}{out_sep}",
                    "",
                    pad = width.saturating_sub(field.width())
                )?;
            }
        }
        out.write_all(b"\n")?;
    }
    Ok(())
}

fn grid(rows: &[String], columns: usize, across: bool, out: &mut impl Write) -> io::Result<()> {
    let maximum = rows.iter().map(|s| s.as_str().width()).max().unwrap_or(0);
    let step = (maximum | 7).saturating_add(1);
    let available = columns.checked_div(step).unwrap_or(0).max(1);
    let height = rows.len().div_ceil(available);
    for row in 0..height {
        let mut cursor = 0_usize;
        for col in 0..available {
            let index = if across {
                row.saturating_mul(available).saturating_add(col)
            } else {
                col.saturating_mul(height).saturating_add(row)
            };
            let Some(text) = rows.get(index) else {
                break;
            };
            let goal = step.saturating_mul(col);
            while cursor < goal {
                out.write_all(b"\t")?;
                cursor = (cursor | 7).saturating_add(1);
            }
            out.write_all(text.as_bytes())?;
            cursor = cursor.saturating_add(text.as_str().width());
        }
        out.write_all(b"\n")?;
    }
    Ok(())
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let mut rows = Vec::new();
        cli_input::for_each(&args.files, |input| {
            let mut row = String::new();
            while input.read_line(&mut row)? > 0 {
                if row.ends_with('\n') {
                    row.pop();
                }
                if !row.trim().is_empty() {
                    rows.push(std::mem::take(&mut row));
                }
                row.clear();
            }
            Ok(())
        })?;
        let mut out = io::BufWriter::new(io::stdout().lock());
        if args.table {
            table(
                &rows,
                args.separator.as_deref(),
                &args.output_separator,
                &mut out,
            )?;
        } else {
            let columns = args
                .columns
                .or_else(|| env::var("COLUMNS").ok()?.parse::<NonZeroUsize>().ok())
                .map_or(80, NonZeroUsize::get);
            grid(&rows, columns, args.fillrows, &mut out)?;
        }
        out.flush()?;
        Ok(ExitCode::SUCCESS)
    })
}
