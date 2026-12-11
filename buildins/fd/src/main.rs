use clap::{Parser, ValueEnum};
use cli_schema::Schema;
use globset::{GlobBuilder, GlobMatcher};
use ignore::{DirEntry, WalkBuilder};
use regex::bytes::{Regex, RegexBuilder};
use std::{
    ffi::OsString,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Clone, Copy, ValueEnum)]
enum Kind {
    #[value(name = "f", alias = "file")]
    File,
    #[value(name = "d", alias = "directory")]
    Directory,
    #[value(name = "l", alias = "symlink", alias = "link")]
    Link,
}

#[derive(Parser, Schema)]
#[command(version, about)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "The independent command switches select traversal and display behaviors."
)]
struct Args {
    #[arg(short = 'H', long, help = "Include hidden entries")]
    hidden: bool,
    #[arg(short = 'I', long, help = "Ignore repository exclusion files")]
    no_ignore: bool,
    #[arg(short = 'L', long, help = "Follow symbolic links")]
    follow: bool,
    #[arg(
        short = 'g',
        long,
        help = "Match a glob instead of a regular expression"
    )]
    glob: bool,
    #[arg(
        short = 's',
        long,
        conflicts_with = "ignore_case",
        help = "Match case exactly"
    )]
    case_sensitive: bool,
    #[arg(short = 'i', long, help = "Ignore case")]
    ignore_case: bool,
    #[arg(short = 'p', long, help = "Match against the full path")]
    full_path: bool,
    #[arg(short = 'a', long, help = "Print absolute paths")]
    absolute_path: bool,
    #[arg(short = '0', long = "print0", help = "End each path with NUL")]
    zero: bool,
    #[arg(
        short = 'q',
        long,
        help = "Return 0 for a match and 1 for no match, silently"
    )]
    quiet: bool,
    #[arg(
        short = 'd',
        long,
        value_name = "DEPTH",
        help = "Limit traversal depth"
    )]
    max_depth: Option<usize>,
    #[arg(
        short = 'e',
        long = "extension",
        value_name = "EXT",
        help = "Require one of the given file extensions"
    )]
    extensions: Vec<OsString>,
    #[arg(
        short = 't',
        long = "type",
        value_enum,
        help = "Restrict results to file, directory or link"
    )]
    kinds: Vec<Kind>,
    #[arg(
        default_value = "",
        value_name = "PATTERN",
        help = "Match entry names by pattern"
    )]
    pattern: String,
    #[arg(value_name = "PATH", help = "Search below these directories")]
    roots: Vec<PathBuf>,
}

enum Matcher {
    Regex(Regex),
    Glob(GlobMatcher),
}
impl Matcher {
    fn new(args: &Args) -> Result<Self, Box<dyn std::error::Error>> {
        let insensitive = args.ignore_case
            || (!args.case_sensitive && !args.pattern.chars().any(char::is_uppercase));
        if args.glob {
            Ok(Self::Glob(
                GlobBuilder::new(&args.pattern)
                    .case_insensitive(insensitive)
                    .literal_separator(true)
                    .build()?
                    .compile_matcher(),
            ))
        } else {
            Ok(Self::Regex(
                RegexBuilder::new(&args.pattern)
                    .case_insensitive(insensitive)
                    .build()?,
            ))
        }
    }
    fn matches(&self, path: &Path) -> bool {
        match self {
            Self::Regex(regex) => regex.is_match(path.as_os_str().as_encoded_bytes()),
            Self::Glob(glob) => glob.is_match(path),
        }
    }
}

fn selected(entry: &DirEntry, args: &Args, matcher: &Matcher) -> io::Result<bool> {
    let path = entry.path();
    let Some(kind) = entry.file_type() else {
        return Ok(false);
    };
    if !args.kinds.is_empty()
        && !args.kinds.iter().any(|requested| match requested {
            Kind::File => kind.is_file(),
            Kind::Directory => kind.is_dir(),
            Kind::Link => kind.is_symlink(),
        })
    {
        return Ok(false);
    }
    if !args.extensions.is_empty()
        && !args.extensions.iter().any(|ext| {
            path.file_name().is_some_and(|name| {
                let value = name.as_encoded_bytes();
                let ext = ext
                    .as_encoded_bytes()
                    .strip_prefix(b".")
                    .unwrap_or_else(|| ext.as_encoded_bytes());
                value
                    .len()
                    .checked_sub(ext.len())
                    .and_then(|cut| value.split_at_checked(cut))
                    .is_some_and(|(stem, suffix)| {
                        stem.ends_with(b".") && suffix.eq_ignore_ascii_case(ext)
                    })
            })
        })
    {
        return Ok(false);
    }
    Ok(if args.full_path {
        matcher.matches(&std::path::absolute(path)?)
    } else {
        matcher.matches(Path::new(entry.file_name()))
    })
}

fn run(args: &Args) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let matcher = Matcher::new(args)?;
    let implicit = args.roots.is_empty();
    let current = PathBuf::from(".");
    let roots = if implicit {
        std::slice::from_ref(&current)
    } else {
        &args.roots
    };
    let mut out = io::BufWriter::new(io::stdout().lock());
    let mut failed = false;
    for root in roots {
        if !root.is_dir() {
            eprintln!("fd: {}: expected a directory", root.display());
            failed = true;
            continue;
        }
        let mut walk = WalkBuilder::new(root);
        if !args.no_ignore {
            walk.add_custom_ignore_filename(".fdignore");
        }
        walk.hidden(!args.hidden)
            .ignore(!args.no_ignore)
            .git_ignore(!args.no_ignore)
            .git_global(!args.no_ignore)
            .git_exclude(!args.no_ignore)
            .follow_links(args.follow)
            .max_depth(args.max_depth)
            .sort_by_file_path(Path::cmp);
        for item in walk.build() {
            let entry = match item {
                Ok(entry) => entry,
                Err(error) => {
                    eprintln!("fd: {error}");
                    failed = true;
                    continue;
                }
            };
            if entry.depth() == 0 || !selected(&entry, args, &matcher)? {
                continue;
            }
            if args.quiet {
                return Ok(ExitCode::SUCCESS);
            }
            let path = entry.path();
            let printed = if args.absolute_path {
                std::path::absolute(path)?
            } else if implicit {
                path.strip_prefix(".").unwrap_or(path).to_owned()
            } else {
                path.to_owned()
            };
            out.write_all(printed.as_os_str().as_encoded_bytes())?;
            if entry.file_type().is_some_and(|kind| kind.is_dir()) {
                out.write_all(b"/")?;
            }
            out.write_all(if args.zero { b"\0" } else { b"\n" })?;
        }
    }
    out.flush()?;
    Ok(if failed || args.quiet {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn main() -> ExitCode {
    Args::run(|| match run(&Args::parse()) {
        Ok(status) => status,
        Err(error) => {
            eprintln!("fd: {error}");
            ExitCode::FAILURE
        }
    })
}
