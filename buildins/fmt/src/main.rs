use clap::Parser;
use cli_schema::Schema;
use std::{
    io::{self, Write},
    num::NonZeroUsize,
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'w',
        long,
        default_value = "75",
        help = "Maximum output width (long words are preserved)"
    )]
    width: NonZeroUsize,
    #[arg(short = 's', long, help = "Wrap each source line independently")]
    split_only: bool,
    #[arg(short = 'u', long, help = "Normalize spaces between words")]
    uniform_spacing: bool,
    #[arg(
        short = 'c',
        long,
        help = "Let the first line of a paragraph have a distinct indentation"
    )]
    crown_margin: bool,
    #[arg(value_name = "FILE", help = "Files to read in order, or - for stdin")]
    files: Vec<PathBuf>,
}

struct Word {
    bytes: Vec<u8>,
    gap: usize,
}
#[derive(Default)]
struct Paragraph {
    words: Vec<Word>,
    first: Vec<u8>,
    rest: Vec<u8>,
    lines: usize,
}

fn columns(bytes: &[u8], initial: usize) -> usize {
    bytes.iter().fold(initial, |n, b| {
        if *b == b'\t' {
            (n | 7).saturating_add(1)
        } else {
            n.saturating_add(1)
        }
    })
}

fn sentence(word: &[u8]) -> bool {
    word.iter()
        .rev()
        .find(|b| !matches!(b, b')' | b']' | b'\'' | b'"'))
        .is_some_and(|c| matches!(c, b'.' | b'?' | b'!'))
}

impl Paragraph {
    fn append(&mut self, content: &[u8], indent: &[u8], uniform: bool) {
        if self.lines == 0 {
            self.first = indent.to_vec();
        }
        if self.lines < 2 {
            self.rest = indent.to_vec();
        }
        self.lines = self.lines.saturating_add(1);
        let mut text = content;
        let mut gap = self
            .words
            .last()
            .map_or(0, |last| if sentence(&last.bytes) { 2 } else { 1 });
        let mut pos = columns(indent, 0);
        while !text.is_empty() {
            let n = text
                .iter()
                .position(|c| matches!(c, b' ' | b'\t'))
                .unwrap_or(text.len());
            let (word, tail) = text.split_at(n);
            self.words.push(Word {
                bytes: word.to_vec(),
                gap,
            });
            pos = pos.saturating_add(word.len());
            let blanks = tail
                .iter()
                .take_while(|c| matches!(c, b' ' | b'\t'))
                .count();
            let (spaces, rest) = tail.split_at(blanks);
            let next = columns(spaces, pos);
            gap = if uniform {
                if sentence(word) && next.saturating_sub(pos) > 1 {
                    2
                } else {
                    1
                }
            } else {
                next.saturating_sub(pos)
            };
            pos = next;
            text = rest;
        }
    }

    fn balanced_breaks(&self, width: usize) -> Option<Vec<usize>> {
        let total = self.words.len();
        if total.saturating_mul(width.min(total)) > 8_000_000 {
            return None;
        }
        let mut ends = vec![total; total];
        let mut cost = vec![usize::MAX; total.saturating_add(1)];
        if let Some(last) = cost.last_mut() {
            *last = 0;
        }
        let rest = columns(&self.rest, 0);
        for start in (0..total).rev() {
            let mut used = if start == 0 {
                columns(&self.first, 0)
            } else {
                rest
            };
            let mut best = usize::MAX;
            let (_, tail) = self.words.split_at(start);
            for (offset, word) in tail.iter().enumerate() {
                let gap = if offset == 0 { 0 } else { word.gap };
                used = used.saturating_add(gap).saturating_add(word.bytes.len());
                if offset != 0 && used > width {
                    break;
                }
                let next = start.saturating_add(offset).saturating_add(1);
                let spare = width.saturating_sub(used);
                let score = spare
                    .saturating_mul(spare)
                    .saturating_add(cost.get(next).copied().unwrap_or(0));
                if offset == 0 || score < best {
                    best = score;
                    if let Some(end) = ends.get_mut(start) {
                        *end = next;
                    }
                }
            }
            if let Some(value) = cost.get_mut(start) {
                *value = best;
            }
        }
        Some(ends)
    }

    fn flush(&mut self, width: usize, out: &mut impl Write) -> io::Result<()> {
        let breaks = self.balanced_breaks(width);
        let mut start = 0_usize;
        let mut remaining = self.words.as_slice();
        let mut indent = self.first.as_slice();
        while !remaining.is_empty() {
            out.write_all(indent)?;
            let mut used = columns(indent, 0);
            let mut take = 0_usize;
            let target = breaks
                .as_ref()
                .and_then(|ends| ends.get(start))
                .map_or(usize::MAX, |end| end.saturating_sub(start));
            for word in remaining.iter().take(target) {
                let gap = if take == 0 { 0 } else { word.gap };
                let next = used.saturating_add(gap).saturating_add(word.bytes.len());
                if take != 0 && next > width {
                    break;
                }
                write!(out, "{:gap$}", "")?;
                out.write_all(&word.bytes)?;
                used = next;
                take = take.saturating_add(1);
            }
            out.write_all(b"\n")?;
            let (_, rest) = remaining.split_at(take);
            remaining = rest;
            start = start.saturating_add(take);
            indent = &self.rest;
        }
        self.words.clear();
        self.lines = 0;
        Ok(())
    }
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let mut out = io::BufWriter::new(io::stdout().lock());
        let width = args.width.get();
        cli_input::for_each(&args.files, |input| {
            let mut p = Paragraph::default();
            let mut line = Vec::new();
            while input.read_until(b'\n', &mut line)? > 0 {
                let body = line.strip_suffix(b"\n").unwrap_or(&line);
                let n = body
                    .iter()
                    .take_while(|b| matches!(b, b' ' | b'\t'))
                    .count();
                let (indent, text) = body.split_at(n);
                if text.is_empty() {
                    p.flush(width, &mut out)?;
                    out.write_all(b"\n")?;
                } else {
                    if args.split_only
                        || p.lines > 0
                            && !(args.crown_margin && p.lines == 1)
                            && columns(&p.rest, 0) != columns(indent, 0)
                    {
                        p.flush(width, &mut out)?;
                    }
                    p.append(text, indent, args.uniform_spacing);
                }
                line.clear();
            }
            p.flush(width, &mut out)
        })?;
        out.flush()?;
        Ok(ExitCode::SUCCESS)
    })
}
