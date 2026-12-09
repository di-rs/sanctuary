use clap::Parser;
use cli_schema::Schema;
use std::{
    collections::HashSet,
    fs::{self, Metadata, ReadDir},
    io::{self, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about, disable_help_flag = true)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "The GNU interface exposes independent traversal and formatting switches"
)]
struct Args {
    #[arg(long,action=clap::ArgAction::Help,help="Print help")]
    help: Option<bool>,
    #[arg(short, long, help = "Print individual files as well as directories")]
    all: bool,
    #[arg(
        short,
        long,
        help = "Only print each operand's total",
        conflicts_with = "max_depth"
    )]
    summarize: bool,
    #[arg(short = 'd', long, help = "Print entries no deeper than this level")]
    max_depth: Option<usize>,
    #[arg(short = 'c', long, help = "Append a grand total")]
    total: bool,
    #[arg(short = 'l', long, help = "Count hard links independently")]
    count_links: bool,
    #[arg(long, help = "Count apparent bytes instead of allocated space")]
    apparent_size: bool,
    #[arg(short = '0', long, help = "End output records with NUL")]
    null: bool,
    #[command(flatten)]
    units: Units,
    #[arg(
        value_name = "FILE",
        default_value = ".",
        help = "Files or directories to summarize"
    )]
    files: Vec<PathBuf>,
}

#[derive(clap::Args)]
#[group(multiple = false)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each boolean selects a documented unit switch"
)]
struct Units {
    #[arg(
        short = 'b',
        long,
        help = "Count apparent bytes and display individual bytes"
    )]
    bytes: bool,
    #[arg(short = 'h', long, help = "Print human-readable binary units")]
    human_readable: bool,
    #[arg(short = 'k', help = "Use 1024-byte display units")]
    kib: bool,
    #[arg(short = 'm', help = "Use 1048576-byte display units")]
    mib: bool,
}
struct Directory {
    path: PathBuf,
    entries: ReadDir,
    size: u64,
}

struct Walk<'a, W> {
    args: &'a Args,
    output: W,
    seen: HashSet<(u64, u64)>,
    max_depth: usize,
    failed: bool,
}

fn human(size: u64) -> String {
    if size < 1024 {
        return size.to_string();
    }
    let mut scaled = u128::from(size);
    let mut unit = 1_u128;
    let mut suffix = 'K';
    for letter in ['K', 'M', 'G', 'T', 'P', 'E'] {
        unit = unit.saturating_mul(1024);
        scaled = u128::from(size).saturating_mul(10).div_ceil(unit);
        suffix = letter;
        if scaled <= 10_230 {
            break;
        }
    }
    if scaled < 100 {
        format!("{}.{}{suffix}", scaled / 10, scaled % 10)
    } else {
        format!("{}{suffix}", scaled.div_ceil(10))
    }
}

impl<W: Write> Walk<'_, W> {
    fn error(&mut self, path: &Path, error: &io::Error) {
        eprintln!("du: {}: {error}", path.display());
        self.failed = true;
    }
    fn report(&mut self, path: &Path, size: u64) -> io::Result<()> {
        if self.args.units.human_readable {
            self.output.write_all(human(size).as_bytes())?;
        } else {
            let unit = if self.args.units.bytes {
                1
            } else if self.args.units.mib {
                1_048_576
            } else {
                1024
            };
            write!(self.output, "{}", size.div_ceil(unit))?;
        }
        self.output.write_all(b"\t")?;
        self.output.write_all(path.as_os_str().as_encoded_bytes())?;
        self.output
            .write_all(if self.args.null { b"\0" } else { b"\n" })
    }
    fn size(&self, meta: &Metadata) -> u64 {
        if self.args.apparent_size || self.args.units.bytes {
            if meta.is_file() || meta.is_symlink() || (cfg!(target_os = "linux") && meta.is_dir()) {
                meta.len()
            } else {
                0
            }
        } else {
            meta.blocks().saturating_mul(512)
        }
    }
    fn visit(&mut self, path: PathBuf, stack: &mut Vec<Directory>) -> io::Result<u64> {
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(error) => {
                self.error(&path, &error);
                return Ok(0);
            }
        };
        if !self.args.count_links
            && (self.args.files.len() > 1 || meta.nlink() > 1)
            && !self.seen.insert((meta.dev(), meta.ino()))
        {
            return Ok(0);
        }
        let size = self.size(&meta);
        if meta.is_dir() {
            match fs::read_dir(&path) {
                Ok(entries) => {
                    stack.push(Directory {
                        path,
                        entries,
                        size,
                    });
                    return Ok(0);
                }
                Err(error) => self.error(&path, &error),
            }
        }
        if stack.len() <= self.max_depth && (stack.is_empty() || self.args.all || meta.is_dir()) {
            self.report(&path, size)?;
        }
        Ok(size)
    }
    fn tree(&mut self, path: &Path) -> io::Result<u64> {
        let mut stack = Vec::new();
        let mut total = self.visit(path.to_owned(), &mut stack)?;
        while let Some(top) = stack.last_mut() {
            match top.entries.next() {
                Some(Ok(entry)) => {
                    let size = self.visit(entry.path(), &mut stack)?;
                    if let Some(parent) = stack.last_mut() {
                        parent.size = parent.size.saturating_add(size);
                    }
                }
                Some(Err(error)) => self.error(&top.path, &error),
                None => {
                    if let Some(done) = stack.pop() {
                        if stack.len() <= self.max_depth {
                            self.report(&done.path, done.size)?;
                        }
                        if let Some(parent) = stack.last_mut() {
                            parent.size = parent.size.saturating_add(done.size);
                        } else {
                            total = done.size;
                        }
                    }
                }
            }
        }
        Ok(total)
    }
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let mut walk = Walk {
            args: &args,
            output: io::BufWriter::new(io::stdout().lock()),
            seen: HashSet::new(),
            max_depth: if args.summarize {
                0
            } else {
                args.max_depth.unwrap_or(usize::MAX)
            },
            failed: false,
        };
        let mut total = 0_u64;
        for path in &args.files {
            total = total.saturating_add(walk.tree(path)?);
        }
        if args.total {
            walk.report(Path::new("total"), total)?;
        }
        walk.output.flush()?;
        Ok(if walk.failed {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        })
    })
}
