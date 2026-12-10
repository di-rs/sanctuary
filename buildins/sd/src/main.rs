use clap::Parser;
use cli_schema::Schema;
use regex::bytes::{NoExpand, Regex, RegexBuilder};
use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, Read, Seek, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'F',
        long,
        short_alias = 's',
        alias = "string-mode",
        help = "Match and replace literal strings"
    )]
    fixed_strings: bool,
    #[arg(short = 'A', long, help = "Allow matches across line breaks")]
    across: bool,
    #[arg(short, long, help = "Print edited bytes and preserve input files")]
    preview: bool,
    #[arg(
        short = 'n',
        long,
        default_value_t = 0,
        help = "Limit replacements per line or across a whole input (zero is unlimited)"
    )]
    max_replacements: usize,
    #[arg(
        short,
        long,
        default_value = "",
        help = "Set regex flags (c, e, i, m, s, w)"
    )]
    flags: String,
    #[arg(help = "Text or pattern to find")]
    find: String,
    #[arg(help = "Replacement text, with optional capture references")]
    replacement: String,
    #[arg(value_name = "FILE", help = "Edit regular files in place")]
    files: Vec<PathBuf>,
}

fn replacement_escapes(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('\\') | None => out.push('\\'),
            Some(next) => {
                out.push('\\');
                out.push(next);
            }
        }
    }
    out
}

struct Edit {
    pattern: Regex,
    replacement: String,
    literal: bool,
    limit: usize,
    across: bool,
}

impl Edit {
    fn compile(args: &Args) -> io::Result<Self> {
        let text = if args.fixed_strings {
            regex::escape(&args.find)
        } else {
            args.find.clone()
        };
        let text = if args.flags.contains('w') {
            format!(r"\b(?:{text})\b")
        } else {
            text
        };
        let mut builder = RegexBuilder::new(&text);
        builder.multi_line(true);
        for flag in args.flags.chars() {
            match flag {
                'c' | 'i' => {
                    builder.case_insensitive(flag == 'i');
                }
                'm' | 'e' => {
                    builder.multi_line(flag == 'm');
                }
                's' => {
                    builder.dot_matches_new_line(true);
                }
                _ => {}
            }
        }
        Ok(Self {
            pattern: builder.build().map_err(io::Error::other)?,
            replacement: if args.fixed_strings {
                args.replacement.clone()
            } else {
                replacement_escapes(&args.replacement)
            },
            literal: args.fixed_strings,
            limit: args.max_replacements,
            across: args.across,
        })
    }

    fn write(&self, input: &[u8], output: &mut impl Write) -> io::Result<()> {
        let replacement = self.replacement.as_bytes();
        let changed = if self.literal {
            self.pattern
                .replacen(input, self.limit, NoExpand(replacement))
        } else {
            self.pattern.replacen(input, self.limit, replacement)
        };
        output.write_all(&changed)
    }

    fn process(&self, mut input: impl BufRead, output: &mut impl Write) -> io::Result<()> {
        let mut buffer = Vec::new();
        if self.across {
            input.read_to_end(&mut buffer)?;
            return self.write(&buffer, output);
        }
        while input.read_until(b'\n', &mut buffer)? > 0 {
            if let Some(line) = buffer.strip_suffix(b"\n") {
                self.write(line, output)?;
                output.write_all(b"\n")?;
            } else {
                self.write(&buffer, output)?;
            }
            buffer.clear();
        }
        Ok(())
    }

    fn file(&self, path: &Path) -> io::Result<()> {
        if !fs::metadata(path)?.is_file() {
            return Err(io::Error::other("expected a regular file"));
        }
        let mut file = File::options().read(true).write(true).open(path)?;
        file.lock()?;
        let mut original = Vec::new();
        file.read_to_end(&mut original)?;
        let mut edited = Vec::new();
        self.process(original.as_slice(), &mut edited)?;
        if original != edited
            && let Err(error) = overwrite(&mut file, &edited)
        {
            overwrite(&mut file, &original).map_err(|rollback| {
                io::Error::other(format!(
                    "{error} (restoring original contents failed: {rollback})"
                ))
            })?;
            return Err(error);
        }
        Ok(())
    }
}

fn overwrite(file: &mut File, bytes: &[u8]) -> io::Result<()> {
    file.rewind()?;
    file.write_all(bytes)?;
    file.set_len(u64::try_from(bytes.len()).map_err(io::Error::other)?)
}

fn run(args: &Args) -> io::Result<()> {
    let edit = Edit::compile(args)?;
    let mut output = io::BufWriter::new(io::stdout().lock());
    if args.files.is_empty() {
        edit.process(io::stdin().lock(), &mut output)?;
    }
    for path in &args.files {
        if args.preview {
            if args.files.len() > 1 {
                writeln!(output, "----- FILE {} -----", path.display())?;
            }
            let file = File::open(path)?;
            edit.process(BufReader::new(file), &mut output)?;
        } else {
            edit.file(path)
                .map_err(|err| io::Error::other(format!("{}: {err}", path.display())))?;
        }
    }
    output.flush()
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| run(&Args::parse()).map(|()| ExitCode::SUCCESS))
}
