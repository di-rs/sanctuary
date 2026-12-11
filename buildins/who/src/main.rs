use chrono::{DateTime, Local};
use clap::Parser;
use cli_schema::Schema;
use std::{
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        long,
        requires = "file",
        value_name = "LAYOUT",
        help = "Interpret FILE as linux32 (384 bytes), linux64 (400 bytes), or darwin"
    )]
    format: Option<cli_utmp::Format>,
    #[arg(
        short = 'q',
        long = "count",
        help = "Print login names and the number of sessions"
    )]
    count: bool,
    #[arg(short = 'H', long = "heading", help = "Print column headings")]
    headings: bool,
    #[arg(
        short = 's',
        long = "short",
        help = "Print the standard session columns"
    )]
    short: bool,
    #[arg(value_name = "FILE", help = "Read login records from FILE")]
    file: Option<PathBuf>,
}

fn padded(out: &mut impl Write, bytes: &[u8], width: usize) -> io::Result<()> {
    out.write_all(bytes)?;
    for _ in 0..width.saturating_sub(bytes.len()) {
        out.write_all(b" ")?;
    }
    out.write_all(b" ")
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let locale = ["LC_ALL", "LC_TIME", "LANG"]
            .into_iter()
            .find_map(|k| std::env::var(k).ok().filter(|s| !s.is_empty()))
            .unwrap_or_default();
        let iso = !matches!(locale.as_str(), "" | "C" | "POSIX");
        let mut out = io::BufWriter::new(io::stdout().lock());
        if args.headings && !args.count {
            padded(&mut out, b"NAME", 8)?;
            padded(&mut out, b"LINE", 12)?;
            padded(&mut out, b"TIME", if iso { 16 } else { 12 })?;
            writeln!(out, "COMMENT")?;
        }
        let mut count = 0u64;
        cli_utmp::visit_with_format(args.file.as_deref(), args.format, |session| {
            if args.count {
                if count != 0 {
                    out.write_all(b" ")?;
                }
                out.write_all(session.user)?;
            } else {
                padded(&mut out, session.user, 8)?;
                padded(&mut out, session.terminal, 12)?;
                if let Some(time) = DateTime::from_timestamp(session.timestamp, 0) {
                    let format = if iso { "%Y-%m-%d %H:%M" } else { "%b %e %H:%M" };
                    write!(out, "{}", time.with_timezone(&Local).format(format))?;
                } else {
                    write!(out, "{}", session.timestamp)?;
                }
                if !session.host.is_empty() {
                    out.write_all(b" (")?;
                    out.write_all(session.host)?;
                    out.write_all(b")")?;
                }
                out.write_all(b"\n")?;
            }
            count = count.saturating_add(1);
            Ok(())
        })?;
        if args.count {
            writeln!(out, "\n# users={count}")?;
        }
        out.flush()?;
        Ok(ExitCode::SUCCESS)
    })
}
