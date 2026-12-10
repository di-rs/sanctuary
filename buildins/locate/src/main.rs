mod database;
use clap::Parser;
use cli_schema::Schema;
use glob::{MatchOptions, Pattern as Glob};
use std::{
    borrow::Cow,
    env,
    ffi::{OsStr, OsString},
    fs::File,
    io::{self, Write},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Match selection and filename output modes are independent CLI options"
)]
struct Args {
    #[arg(
        short = 'd',
        long = "database",
        value_name = "PATH",
        help = "Read colon-separated databases (default: LOCATE_PATH or the system database)"
    )]
    databases: Option<OsString>,
    #[arg(short = 'i', long, help = "Ignore ASCII case when matching")]
    ignore_case: bool,
    #[arg(short = 'b', long, help = "Match only the final component")]
    basename: bool,
    #[arg(short = 'A', long, help = "Require every supplied pattern to match")]
    all: bool,
    #[arg(short = 'e', long, help = "Print only paths still present on disk")]
    existing: bool,
    #[arg(short = 'l', long, help = "Stop after this many matches")]
    limit: Option<usize>,
    #[arg(short = 'c', long, help = "Print the number of matches")]
    count: bool,
    #[arg(short = '0', long, help = "Separate output paths with NUL")]
    null: bool,
    #[arg(
        value_name = "PATTERN",
        required = true,
        help = "Search for a substring or shell wildcard pattern"
    )]
    patterns: Vec<OsString>,
}
enum Pattern {
    Literal(Vec<u8>),
    Glob(Glob),
}
fn bytes_as_chars(bytes: &[u8]) -> Cow<'_, str> {
    if bytes.is_ascii()
        && let Ok(ascii) = str::from_utf8(bytes)
    {
        return Cow::Borrowed(ascii);
    }
    Cow::Owned(bytes.iter().copied().map(char::from).collect())
}
impl Pattern {
    fn new(raw: &OsStr) -> io::Result<Self> {
        let bytes = raw.as_bytes();
        if bytes
            .iter()
            .any(|b| matches!(b, b'*' | b'?' | b'[' | b'\\'))
        {
            let mut translated = String::new();
            let pattern = bytes_as_chars(bytes);
            let mut input = pattern.chars();
            while let Some(c) = input.next() {
                if c == '\\' {
                    if let Some(next) = input.next() {
                        translated.push_str(&Glob::escape(&next.to_string()));
                    } else {
                        return Err(io::Error::other("trailing backslash in pattern"));
                    }
                } else if c != '*' || !translated.ends_with('*') {
                    translated.push(c);
                }
            }
            Ok(Self::Glob(
                Glob::new(&translated).map_err(io::Error::other)?,
            ))
        } else {
            Ok(Self::Literal(bytes.to_vec()))
        }
    }
    fn matches(&self, path: &[u8], fold: bool) -> bool {
        match self {
            Self::Glob(g) => g.matches_with(
                &bytes_as_chars(path),
                MatchOptions {
                    case_sensitive: !fold,
                    require_literal_separator: false,
                    require_literal_leading_dot: false,
                },
            ),
            Self::Literal(part) => {
                part.is_empty()
                    || path.windows(part.len()).any(|v| {
                        if fold {
                            v.eq_ignore_ascii_case(part)
                        } else {
                            v == part
                        }
                    })
            }
        }
    }
}
fn roots(path: Option<&OsString>) -> Vec<PathBuf> {
    if let Some(list) = path
        .cloned()
        .or_else(|| env::var_os("LOCATE_PATH"))
        .filter(|p| !p.is_empty())
    {
        return env::split_paths(&list).collect();
    }
    if cfg!(target_os = "macos") {
        vec![PathBuf::from("/var/db/locate.database")]
    } else {
        vec![PathBuf::from("/var/lib/mlocate/mlocate.db")]
    }
}
fn run(args: &Args, out: &mut impl Write) -> io::Result<ExitCode> {
    let patterns = args
        .patterns
        .iter()
        .map(|s| Pattern::new(s))
        .collect::<io::Result<Vec<_>>>()?;
    let mut found = 0usize;
    for root in roots(args.databases.as_ref()) {
        if args.limit == Some(found) {
            break;
        }
        let file = File::open(&root)
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", root.display())))?;
        database::visit(io::BufReader::new(file), &mut |path| {
            let value = if args.basename {
                path.rsplit(|&b| b == b'/').next().unwrap_or(path)
            } else {
                path
            };
            let mut hits = patterns.iter().map(|p| p.matches(value, args.ignore_case));
            if (if args.all {
                hits.all(|s| s)
            } else {
                hits.any(|s| s)
            }) && (!args.existing || Path::new(OsStr::from_bytes(path)).exists())
            {
                found = found.saturating_add(1);
                if !args.count {
                    out.write_all(path)?;
                    out.write_all(if args.null { b"\0" } else { b"\n" })?;
                }
            }
            Ok(args.limit.is_none_or(|n| found < n))
        })?;
    }
    if args.count {
        writeln!(out, "{found}")?;
    }
    Ok(if found > 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let mut out = io::BufWriter::new(io::stdout().lock());
        let status = run(&Args::parse(), &mut out).unwrap_or_else(|e| {
            eprintln!("locate: {e}");
            ExitCode::FAILURE
        });
        out.flush()?;
        Ok(status)
    })
}
