use clap::Parser;
use cli_schema::Schema;
use globset::{Glob, GlobSet, GlobSetBuilder};
use std::{
    env,
    ffi::{OsStr, OsString},
    fs,
    io::{self, Write},
    num::NonZeroUsize,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each switch controls a separate tree listing feature"
)]
struct Args {
    #[arg(short = 'a', help = "Include hidden entries")]
    all: bool,
    #[arg(short = 'd', help = "List directories only")]
    directories: bool,
    #[arg(short = 'f', help = "Print full path names")]
    full: bool,
    #[arg(short = 'i', help = "Omit branch indentation")]
    plain: bool,
    #[arg(short = 'F', help = "Append file-type indicators")]
    classify: bool,
    #[arg(short = 'n', help = "Disable color (the default)")]
    no_color: bool,
    #[arg(short = 'L', help = "Descend at most this many levels")]
    level: Option<NonZeroUsize>,
    #[arg(
        short = 'I',
        value_name = "PATTERN",
        help = "Ignore matching basenames; separate alternatives with |"
    )]
    ignore: Vec<String>,
    #[arg(long = "dirsfirst", help = "List directories before other entries")]
    dirs_first: bool,
    #[arg(long = "noreport", help = "Omit the counts at the end")]
    no_report: bool,
    #[arg(
        long,
        value_name = "ENCODING",
        help = "Use ASCII or UTF-8 branch characters"
    )]
    charset: Option<String>,
    #[arg(
        default_value = ".",
        value_name = "DIRECTORY",
        help = "Roots to display"
    )]
    roots: Vec<PathBuf>,
}

struct Entry {
    path: PathBuf,
    name: OsString,
    target: Option<PathBuf>,
    directory: bool,
    executable: bool,
}
struct Visit {
    entry: Entry,
    prefix: String,
    last: bool,
    level: usize,
}
struct Display<'a> {
    args: &'a Args,
    ignore: GlobSet,
    utf8: bool,
    directories: u64,
    files: u64,
    failed: bool,
}
impl Display<'_> {
    fn children(&self, path: &Path) -> io::Result<Vec<Entry>> {
        let mut entries = Vec::new();
        for item in fs::read_dir(path)? {
            let item = item?;
            let name = item.file_name();
            if (!self.args.all && name.as_bytes().starts_with(b".")) || self.ignore.is_match(&name)
            {
                continue;
            }
            let path = item.path();
            let meta = fs::symlink_metadata(&path)?;
            let target = if meta.is_symlink() {
                Some(fs::read_link(&path)?)
            } else {
                None
            };
            let directory = meta.is_dir()
                || (target.is_some() && fs::metadata(&path).is_ok_and(|m| m.is_dir()));
            if !self.args.directories || directory {
                entries.push(Entry {
                    path,
                    name,
                    target,
                    directory,
                    executable: meta.is_file() && meta.mode() & 0o111 != 0,
                });
            }
        }
        entries.sort_unstable_by(|l, r| {
            (self.args.dirs_first && r.directory)
                .cmp(&(self.args.dirs_first && l.directory))
                .then_with(|| l.name.cmp(&r.name))
        });
        Ok(entries)
    }
    fn label(&self, out: &mut impl Write, name: &OsStr) -> io::Result<()> {
        if self.utf8
            && let Some(s) = name.to_str()
            && !s.chars().any(char::is_control)
        {
            return out.write_all(name.as_encoded_bytes());
        }
        for &byte in name.as_bytes() {
            if byte == b' ' || byte.is_ascii_graphic() {
                out.write_all(&[byte])?;
            } else {
                write!(out, "\\{byte:03o}")?;
            }
        }
        Ok(())
    }
    fn push(stack: &mut Vec<Visit>, entries: Vec<Entry>, prefix: &str, level: usize) {
        for (i, entry) in entries.into_iter().rev().enumerate() {
            stack.push(Visit {
                entry,
                prefix: prefix.to_owned(),
                last: i == 0,
                level,
            });
        }
    }
    fn tree(&mut self, root: &Path, out: &mut impl Write) -> io::Result<()> {
        self.label(out, root.as_os_str())?;
        let mut stack = Vec::new();
        if let Ok(entries) = self.children(root) {
            if self.args.classify {
                out.write_all(b"/")?;
            }
            out.write_all(b"\n")?;
            if !entries.is_empty() {
                self.directories = self.directories.saturating_add(1);
            }
            Self::push(&mut stack, entries, "", 1);
        } else {
            out.write_all(b"  [error opening dir]\n")?;
            if root.is_file() {
                self.files = self.files.saturating_add(1);
            } else {
                self.failed = true;
            }
        }
        while let Some(visit) = stack.pop() {
            let entry = visit.entry;
            if !self.args.plain {
                out.write_all(visit.prefix.as_bytes())?;
                let branch = match (self.utf8, visit.last) {
                    (true, true) => "└── ",
                    (true, false) => "├── ",
                    (false, true) => "`-- ",
                    (false, false) => "|-- ",
                };
                out.write_all(branch.as_bytes())?;
            }
            self.label(
                out,
                if self.args.full {
                    entry.path.as_os_str()
                } else {
                    entry.name.as_os_str()
                },
            )?;
            if let Some(link) = &entry.target {
                out.write_all(b" -> ")?;
                self.label(out, link.as_os_str())?;
            }
            if self.args.classify {
                if entry.directory {
                    out.write_all(b"/")?;
                } else if entry.executable {
                    out.write_all(b"*")?;
                }
            }
            let descend = entry.directory
                && entry.target.is_none()
                && self.args.level.is_none_or(|n| visit.level < n.get());
            if entry.directory {
                self.directories = self.directories.saturating_add(1);
            } else {
                self.files = self.files.saturating_add(1);
            }
            if descend {
                if let Ok(entries) = self.children(&entry.path) {
                    let next = if visit.last {
                        "    "
                    } else if self.utf8 {
                        "│\u{a0}\u{a0} "
                    } else {
                        "|   "
                    };
                    let prefix = if self.args.plain {
                        String::new()
                    } else {
                        visit.prefix + next
                    };
                    Self::push(&mut stack, entries, &prefix, visit.level.saturating_add(1));
                } else {
                    out.write_all(b"  [error opening dir]")?;
                    self.failed = true;
                }
            }
            out.write_all(b"\n")?;
        }
        Ok(())
    }
}
fn run(args: &Args) -> io::Result<ExitCode> {
    let locale = args
        .charset
        .clone()
        .or_else(|| {
            ["LC_ALL", "LC_CTYPE", "LANG"]
                .into_iter()
                .find_map(|k| env::var(k).ok().filter(|s| !s.is_empty()))
        })
        .unwrap_or_default()
        .to_ascii_lowercase();
    if args.charset.is_some() && !matches!(locale.as_str(), "ascii" | "utf-8" | "utf8") {
        eprintln!("tree: unsupported charset");
        return Ok(ExitCode::from(1));
    }
    let mut patterns = GlobSetBuilder::new();
    for item in args.ignore.iter().flat_map(|s| s.split('|')) {
        patterns.add(Glob::new(item).map_err(io::Error::other)?);
    }
    let mut display = Display {
        args,
        ignore: patterns.build().map_err(io::Error::other)?,
        utf8: locale.contains("utf-8") || locale.contains("utf8"),
        directories: 0,
        files: 0,
        failed: false,
    };
    let mut out = io::BufWriter::new(io::stdout().lock());
    for root in &args.roots {
        display.tree(root, &mut out)?;
    }
    if !args.no_report {
        write!(
            out,
            "\n{} {}",
            display.directories,
            if display.directories == 1 {
                "directory"
            } else {
                "directories"
            }
        )?;
        if !args.directories {
            write!(
                out,
                ", {} {}",
                display.files,
                if display.files == 1 { "file" } else { "files" }
            )?;
        }
        out.write_all(b"\n")?;
    }
    out.flush()?;
    Ok(if display.failed {
        ExitCode::from(2)
    } else {
        ExitCode::SUCCESS
    })
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| run(&Args::parse()))
}
