use clap::Parser;
use cli_schema::Schema;
use ignore::{
    Walk, WalkBuilder,
    overrides::{Override, OverrideBuilder},
};
use regex::bytes::{RegexSet, RegexSetBuilder};
use std::{
    ffi::OsString,
    fs::{File, Metadata},
    io::{self, BufRead, BufReader, Write},
    os::{
        fd::AsFd,
        unix::fs::{FileTypeExt, MetadataExt},
    },
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "The independent switches mirror the public search interface."
)]
struct Args {
    #[arg(short = 'n', long, help = "Print line numbers")]
    line_number: bool,
    #[arg(short = 'i', long, help = "Ignore letter case")]
    ignore_case: bool,
    #[arg(short = 'F', long, help = "Treat patterns as literals")]
    fixed_strings: bool,
    #[arg(short = 'v', long, help = "Select lines that do not match")]
    invert_match: bool,
    #[arg(
        short = 'c',
        long,
        help = "Print the number of selected lines per file"
    )]
    count: bool,
    #[arg(short = 'l', long, help = "Print the paths containing a selected line")]
    files_with_matches: bool,
    #[arg(short = 'q', long, help = "Stop at the first selected line")]
    quiet: bool,
    #[arg(long, help = "List searchable files")]
    files: bool,
    #[arg(long, help = "Include hidden files and directories")]
    hidden: bool,
    #[arg(long, help = "Ignore repository exclusion files")]
    no_ignore: bool,
    #[arg(
        short = 'H',
        long,
        conflicts_with = "no_filename",
        help = "Always prefix results with the path"
    )]
    with_filename: bool,
    #[arg(short = 'I', long, help = "Omit file path prefixes")]
    no_filename: bool,
    #[arg(
        short = 'g',
        long = "glob",
        value_name = "GLOB",
        help = "Include a glob, or exclude it with !"
    )]
    globs: Vec<String>,
    #[arg(
        short = 'e',
        long = "regexp",
        value_name = "PATTERN",
        help = "Add a pattern; any match selects the line"
    )]
    patterns: Vec<String>,
    #[arg(
        value_name = "PATTERN_OR_PATH",
        help = "A pattern followed by optional file and directory paths"
    )]
    operands: Vec<OsString>,
}

fn descriptor_metadata(fd: &impl AsFd) -> io::Result<Metadata> {
    File::from(fd.as_fd().try_clone_to_owned()?).metadata()
}

fn stream_stdin() -> bool {
    descriptor_metadata(&io::stdin()).is_ok_and(|metadata| {
        let kind = metadata.file_type();
        kind.is_file() || kind.is_fifo() || kind.is_socket()
    })
}

fn is_output_file(
    output: Option<&Metadata>,
    input_metadata: impl FnOnce() -> io::Result<Metadata>,
) -> io::Result<bool> {
    let Some(output) = output else {
        return Ok(false);
    };
    let input = input_metadata()?;
    Ok(input.is_file() && (input.dev(), input.ino()) == (output.dev(), output.ino()))
}

fn read_text_line(input: &mut impl BufRead, line: &mut Vec<u8>) -> io::Result<bool> {
    loop {
        let chunk = input.fill_buf()?;
        if chunk.is_empty() {
            return Ok(!line.is_empty());
        }
        let end = chunk.iter().position(|byte| matches!(byte, 0 | b'\n'));
        if let Some(end) = end {
            let (text, rest) = chunk.split_at(end);
            if rest.first() == Some(&0) {
                return Ok(false);
            }
            line.extend_from_slice(text);
            input.consume(end.saturating_add(1));
            return Ok(true);
        }
        let consumed = chunk.len();
        line.extend_from_slice(chunk);
        input.consume(consumed);
    }
}

fn search(
    input: &mut impl BufRead,
    path: &Path,
    args: &Args,
    patterns: &RegexSet,
    prefix: bool,
    out: &mut impl Write,
) -> io::Result<bool> {
    let mut bytes = Vec::new();
    let mut number = 0_usize;
    let mut count = 0_usize;
    while read_text_line(input, &mut bytes)? {
        number = number.saturating_add(1);
        let line = &bytes;
        if patterns.is_match(line) != args.invert_match {
            count = count.saturating_add(1);
            if args.quiet {
                return Ok(true);
            }
            if args.files_with_matches {
                out.write_all(path.as_os_str().as_encoded_bytes())?;
                out.write_all(b"\n")?;
                return Ok(true);
            }
            if !args.count {
                if prefix {
                    out.write_all(path.as_os_str().as_encoded_bytes())?;
                    out.write_all(b":")?;
                }
                if args.line_number {
                    write!(out, "{number}:")?;
                }
                out.write_all(line)?;
                out.write_all(b"\n")?;
            }
        }
        bytes.clear();
    }
    if args.count && count != 0 {
        if prefix {
            out.write_all(path.as_os_str().as_encoded_bytes())?;
            out.write_all(b":")?;
        }
        writeln!(out, "{count}")?;
    }
    Ok(count != 0)
}

fn inputs(args: &mut Args) -> Result<(RegexSet, Vec<PathBuf>, bool), Box<dyn std::error::Error>> {
    let mut operands = std::mem::take(&mut args.operands).into_iter();
    if !args.files && args.patterns.is_empty() {
        let pat = operands
            .next()
            .ok_or("a search pattern is required")?
            .into_string()
            .map_err(|_| "pattern must be UTF-8")?;
        args.patterns.push(pat);
    }
    let patterns = RegexSetBuilder::new(args.patterns.iter().map(|p| {
        if args.fixed_strings {
            regex::escape(p)
        } else {
            p.clone()
        }
    }))
    .case_insensitive(args.ignore_case)
    .build()?;
    let mut paths: Vec<PathBuf> = operands.map(PathBuf::from).collect();
    let implicit = paths.is_empty();
    if implicit {
        paths.push(PathBuf::from(if !args.files && stream_stdin() {
            "-"
        } else {
            "."
        }));
    }
    Ok((patterns, paths, implicit))
}

fn searchable_paths(path: &Path, args: &Args, overrides: &Override) -> Walk {
    WalkBuilder::new(path)
        .hidden(!args.hidden)
        .ignore(!args.no_ignore)
        .git_ignore(!args.no_ignore)
        .git_global(!args.no_ignore)
        .git_exclude(!args.no_ignore)
        .overrides(overrides.clone())
        .sort_by_file_path(Path::cmp)
        .build()
}

fn run(mut args: Args) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let (patterns, paths, implicit) = inputs(&mut args)?;
    let mut overrides = OverrideBuilder::new(".");
    for glob in &args.globs {
        overrides.add(glob)?;
    }
    let overrides = overrides.build()?;
    let prefix = !args.no_filename
        && (args.with_filename || paths.len() > 1 || paths.first().is_some_and(|p| p.is_dir()));
    let stdout = io::stdout();
    let output_file = if args.files {
        None
    } else {
        let metadata = descriptor_metadata(&stdout)?;
        metadata.is_file().then_some(metadata)
    };
    let mut out = io::BufWriter::new(stdout.lock());
    let mut found = false;
    let mut failed = false;
    for path in paths {
        if !args.files && path == Path::new("-") {
            if is_output_file(output_file.as_ref(), || descriptor_metadata(&io::stdin()))? {
                continue;
            }
            found |= search(
                &mut io::stdin().lock(),
                Path::new("<stdin>"),
                &args,
                &patterns,
                prefix,
                &mut out,
            )?;
        } else {
            for entry in searchable_paths(&path, &args, &overrides) {
                let entry = match entry {
                    Ok(value) => value,
                    Err(error) => {
                        eprintln!("rg: {error}");
                        failed = true;
                        continue;
                    }
                };
                if entry.file_type().is_none_or(|t| !t.is_file())
                    && !(entry.depth() == 0 && entry.path().is_file())
                {
                    continue;
                }
                let name = if implicit {
                    entry
                        .path()
                        .strip_prefix(".")
                        .unwrap_or_else(|_| entry.path())
                } else {
                    entry.path()
                };
                if args.files {
                    out.write_all(name.as_os_str().as_encoded_bytes())?;
                    out.write_all(b"\n")?;
                    found = true;
                    continue;
                }
                match File::open(entry.path()) {
                    Ok(file) => {
                        if is_output_file(output_file.as_ref(), || file.metadata())? {
                            continue;
                        }
                        found |= search(
                            &mut BufReader::new(file),
                            name,
                            &args,
                            &patterns,
                            prefix,
                            &mut out,
                        )?;
                    }
                    Err(error) => {
                        eprintln!("rg: {}: {error}", entry.path().display());
                        failed = true;
                    }
                }
                if found && args.quiet {
                    break;
                }
            }
        }
        if found && args.quiet {
            break;
        }
    }
    out.flush()?;
    Ok(if failed && !(args.quiet && found) {
        ExitCode::from(2)
    } else if found {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn main() -> ExitCode {
    Args::run(|| match run(Args::parse()) {
        Ok(status) => status,
        Err(error) => {
            eprintln!("rg: {error}");
            ExitCode::from(2)
        }
    })
}
