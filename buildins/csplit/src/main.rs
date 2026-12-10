use clap::Parser;
use cli_schema::Schema;
use regex::bytes::{Regex, RegexBuilder};
use std::{
    ffi::OsString,
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read, Write},
    num::NonZeroUsize,
    ops::Range,
    os::unix::fs::MetadataExt,
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'f',
        long,
        default_value = "xx",
        help = "Start each output filename with PREFIX"
    )]
    prefix: OsString,
    #[arg(
        short = 'n',
        long,
        default_value = "2",
        help = "Minimum width of the numeric suffix"
    )]
    digits: NonZeroUsize,
    #[arg(
        short = 's',
        visible_short_alias = 'q',
        long,
        alias = "silent",
        help = "Suppress output byte counts"
    )]
    quiet: bool,
    #[arg(short = 'z', long, help = "Omit empty output files")]
    elide_empty_files: bool,
    #[arg(value_name = "FILE", help = "Input file, or - for standard input")]
    file: PathBuf,
    #[arg(
        required = true,
        value_name = "PATTERN",
        help = "Line number, /expression/[offset], %expression%[offset], or a repetition {N} or {*}"
    )]
    patterns: Vec<String>,
}

enum Pattern {
    Line(NonZeroUsize),
    Search {
        expression: Regex,
        offset: isize,
        keep: bool,
    },
}

struct BracketMember<'a> {
    text: &'a str,
    range_endpoint: bool,
}

fn bracket_member<'a>(chars: &mut std::str::Chars<'a>) -> io::Result<BracketMember<'a>> {
    let source = chars.as_str();
    let first = chars
        .next()
        .ok_or_else(|| io::Error::other("unclosed bracket expression"))?;
    let delimiter = match (first, chars.clone().next()) {
        ('[', Some(':')) => ":]",
        ('[', Some('.')) => ".]",
        ('[', Some('=')) => "=]",
        _ => {
            return Ok(BracketMember {
                text: source.split_at(first.len_utf8()).0,
                range_endpoint: true,
            });
        }
    };
    chars.next();
    let (name, rest) = chars
        .as_str()
        .split_once(delimiter)
        .ok_or_else(|| io::Error::other("unclosed bracket member"))?;
    *chars = rest.chars();
    if delimiter == ":]" {
        return Ok(BracketMember {
            text: source.split_at(source.len().saturating_sub(rest.len())).0,
            range_endpoint: false,
        });
    }
    if name.len() != 1 {
        return Err(io::Error::other("invalid byte collation element"));
    }
    Ok(BracketMember {
        text: name,
        range_endpoint: delimiter == ".]",
    })
}

fn class_text(converted: &mut String, member: &str) {
    if matches!(member, "\\" | "[" | "]" | "-" | "^" | "&" | "~") {
        converted.push('\\');
    }
    converted.push_str(member);
}

fn bracket_expression(chars: &mut std::str::Chars<'_>, converted: &mut String) -> io::Result<()> {
    let negated = chars.as_str().starts_with('^');
    if negated {
        chars.next();
    }
    let mut members = String::new();
    loop {
        let first = bracket_member(chars)?;
        if let Some(after_dash) = chars.as_str().strip_prefix('-')
            && !after_dash.starts_with(']')
            && !after_dash.is_empty()
        {
            chars.next();
            let last = bracket_member(chars)?;
            if !first.range_endpoint || !last.range_endpoint {
                return Err(io::Error::other("invalid bracket range endpoint"));
            }
            if first.text <= last.text {
                class_text(&mut members, first.text);
                members.push('-');
                class_text(&mut members, last.text);
            }
        } else {
            class_text(&mut members, first.text);
        }
        if chars.as_str().starts_with(']') {
            chars.next();
            break;
        }
    }
    if members.is_empty() {
        converted.push_str(if negated {
            r"[\x00-\xFF]"
        } else {
            r"[^\x00-\xFF]"
        });
    } else {
        converted.push('[');
        if negated {
            converted.push('^');
        }
        converted.push_str(&members);
        converted.push(']');
    }
    Ok(())
}

fn basic(pattern: &str) -> io::Result<Regex> {
    let mut converted = String::new();
    let mut chars = pattern.chars();
    let mut branch_start = true;
    let mut can_repeat = false;
    while let Some(c) = chars.next() {
        if c == '[' {
            bracket_expression(&mut chars, &mut converted)?;
            branch_start = false;
            can_repeat = true;
        } else if c == '\\' {
            let escaped = chars
                .next()
                .ok_or_else(|| io::Error::other("incomplete regex escape"))?;
            branch_start = matches!(escaped, '(' | '|');
            let operator = "}()|".contains(escaped) || (can_repeat && "+?{".contains(escaped));
            if operator || matches!(escaped, '/' | '%') {
                converted.push(escaped);
            } else {
                converted.extend(['\\', escaped]);
            }
            can_repeat = !branch_start;
        } else {
            let rest = chars.as_str();
            let branch_end = rest.is_empty() || rest.starts_with(r"\)") || rest.starts_with(r"\|");
            let start_anchor = c == '^' && branch_start;
            if "+?{}()|".contains(c)
                || (c == '*' && !can_repeat)
                || (c == '^' && !branch_start)
                || (c == '$' && !branch_end)
            {
                converted.push('\\');
            }
            converted.push(c);
            can_repeat = !start_anchor;
            branch_start = false;
        }
    }
    RegexBuilder::new(&converted)
        .unicode(false)
        .build()
        .map_err(io::Error::other)
}

fn pattern(source: &str) -> io::Result<Pattern> {
    if let Ok(line) = source.parse() {
        return Ok(Pattern::Line(line));
    }
    let delimiter = source
        .chars()
        .next()
        .filter(|c| matches!(c, '/' | '%'))
        .ok_or_else(|| io::Error::other("invalid split pattern"))?;
    let (_, tail) = source.split_at(1);
    let (expression, amount) = tail
        .rsplit_once(delimiter)
        .ok_or_else(|| io::Error::other("missing closing delimiter"))?;
    let offset = if amount.is_empty() {
        0
    } else {
        amount.parse::<isize>().map_err(io::Error::other)?
    };
    Ok(Pattern::Search {
        expression: basic(expression)?,
        offset,
        keep: delimiter == '/',
    })
}

fn line_starts(data: &[u8]) -> Vec<usize> {
    let mut starts = vec![0];
    for line in data.split_inclusive(|b| *b == b'\n') {
        starts.push(
            starts
                .last()
                .copied()
                .unwrap_or(0_usize)
                .saturating_add(line.len()),
        );
    }
    starts
}

fn segments(data: &[u8], patterns: &[String]) -> io::Result<Vec<Range<usize>>> {
    let starts = line_starts(data);
    let lines = starts.len().saturating_sub(1);
    let mut pieces = Vec::new();
    let mut begin = 0;
    let mut search = 0;
    let mut patterns = patterns.iter().peekable();
    let mut final_piece = true;
    while let Some(raw) = patterns.next() {
        let rule = pattern(raw)?;
        let repeats = if let Some(count) = patterns
            .peek()
            .and_then(|s| s.strip_prefix('{')?.strip_suffix('}'))
        {
            let count = if count == "*" {
                None
            } else {
                Some(count.parse::<usize>().map_err(io::Error::other)?)
            };
            patterns.next();
            count
        } else {
            Some(0)
        };
        let mut iteration = 0_usize;
        loop {
            if repeats.is_some_and(|repeat| iteration > repeat) {
                break;
            }
            iteration = iteration
                .checked_add(1)
                .ok_or_else(|| io::Error::other("repetition overflow"))?;
            let (boundary, keep) = match &rule {
                Pattern::Line(n) => {
                    let line = n
                        .get()
                        .checked_mul(iteration)
                        .and_then(|i| i.checked_sub(1))
                        .filter(|index| *index < lines)
                        .ok_or_else(|| io::Error::other("line number outside input"))?;
                    (line, true)
                }
                Pattern::Search {
                    expression,
                    offset,
                    keep,
                } => {
                    let found = (search.max(begin)..lines).find(|&i| {
                        starts
                            .get(i)
                            .zip(starts.get(i.saturating_add(1)))
                            .and_then(|(&a, &b)| data.get(a..b))
                            .is_some_and(|line| {
                                expression.is_match(line.strip_suffix(b"\n").unwrap_or(line))
                            })
                    });
                    let Some(found) = found else {
                        if repeats.is_none() {
                            final_piece = *keep;
                            break;
                        }
                        return Err(io::Error::other("regular expression did not match"));
                    };
                    let boundary = found
                        .checked_add_signed(*offset)
                        .filter(|i| *i <= lines)
                        .ok_or_else(|| io::Error::other("offset outside input"))?;
                    search = found.max(boundary).saturating_add(1);
                    (boundary, *keep)
                }
            };
            if boundary < begin {
                return Err(io::Error::other("split precedes previous boundary"));
            }
            if keep {
                let start = starts
                    .get(begin)
                    .copied()
                    .ok_or_else(|| io::Error::other("invalid start"))?;
                let end = starts
                    .get(boundary)
                    .copied()
                    .ok_or_else(|| io::Error::other("invalid boundary"))?;
                pieces.push(start..end);
            }
            begin = boundary;
        }
    }
    if final_piece {
        pieces.push(starts.get(begin).copied().unwrap_or(data.len())..data.len());
    }
    Ok(pieces)
}

#[derive(Default)]
struct NewPieces(Vec<(PathBuf, (u64, u64))>);

fn identity(metadata: &Metadata) -> (u64, u64) {
    (metadata.dev(), metadata.ino())
}

impl NewPieces {
    fn open(&mut self, path: PathBuf) -> io::Result<(File, Metadata)> {
        let (file, created) = match File::create_new(&path) {
            Ok(file) => (file, true),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => (
                OpenOptions::new()
                    .create(true)
                    .truncate(false)
                    .write(true)
                    .open(&path)?,
                false,
            ),
            Err(error) => return Err(error),
        };
        let metadata = file.metadata()?;
        if created {
            self.0.push((path, identity(&metadata)));
        }
        Ok((file, metadata))
    }

    fn keep(mut self) {
        self.0.clear();
    }
}

impl Drop for NewPieces {
    fn drop(&mut self) {
        for (path, created) in &self.0 {
            if fs::symlink_metadata(path)
                .is_ok_and(|entry| entry.is_file() && identity(&entry) == *created)
            {
                let _ = fs::remove_file(path);
            }
        }
    }
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let width = args.digits.get();
        if width > 255 {
            return Err(io::Error::other("suffix exceeds filename length"));
        }
        let (source, mut input) = cli_input::open_with_metadata(&args.file)?;
        let mut data = Vec::new();
        input.read_to_end(&mut data)?;
        let mut out = io::BufWriter::new(io::stdout().lock());
        let pieces = segments(&data, &args.patterns)?;
        let mut new_pieces = NewPieces::default();
        for (sequence, piece) in pieces
            .into_iter()
            .filter(|chunk| !args.elide_empty_files || !chunk.is_empty())
            .enumerate()
        {
            let mut name = args.prefix.clone();
            name.push(format!("{sequence:0width$}"));
            let (mut file, destination) = new_pieces.open(name.into())?;
            if identity(&source) == identity(&destination) {
                return Err(io::Error::other("output would overwrite the input"));
            }
            if destination.is_file() {
                file.set_len(0)?;
            }
            let content = data
                .get(piece)
                .ok_or_else(|| io::Error::other("invalid output boundary"))?;
            file.write_all(content)?;
            if !args.quiet {
                writeln!(out, "{}", content.len())?;
            }
        }
        out.flush()?;
        new_pieces.keep();
        Ok(ExitCode::SUCCESS)
    })
}
