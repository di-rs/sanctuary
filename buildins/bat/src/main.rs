mod highlight;
mod ranges;

use clap::{Parser, ValueEnum};
use cli_schema::Schema;
use highlight::{Language, Lexer};
use ranges::Range;
use std::{
    fs::File,
    io::{self, BufRead, BufReader, BufWriter, IsTerminal, Write},
    path::PathBuf,
    process::{Child, Command, ExitCode, Stdio},
};

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Mode {
    Auto,
    Always,
    Never,
}
impl Mode {
    const fn enabled(self, terminal: bool) -> bool {
        matches!(self, Self::Always) || (matches!(self, Self::Auto) && terminal)
    }
}
#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Style {
    Plain,
    Numbers,
}
#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short='p',long,action=clap::ArgAction::Count,overrides_with="number",help="Use plain output without line numbers; repeat to disable paging")]
    plain: u8,
    #[arg(
        short = 'n',
        long,
        overrides_with = "plain",
        help = "Show original line numbers, including in a pipe"
    )]
    number: bool,
    #[arg(
        long,
        value_enum,
        default_value = "auto",
        help = "Control ANSI syntax colors"
    )]
    color: Mode,
    #[arg(
        long,
        value_enum,
        default_value = "auto",
        help = "Enable style decorations automatically, always, or never"
    )]
    decorations: Mode,
    #[arg(
        long,
        value_enum,
        default_value = "numbers",
        help = "Choose plain output or line numbers"
    )]
    style: Style,
    #[arg(
        long,
        value_enum,
        default_value = "auto",
        help = "Display interactive output using less"
    )]
    paging: Mode,
    #[arg(
        short = 'l',
        long,
        value_name = "LANGUAGE",
        help = "Select a syntax language instead of inferring it from the filename"
    )]
    language: Option<Language>,
    #[arg(
        short = 'r',
        long = "line-range",
        value_name = "RANGE",
        allow_hyphen_values = true,
        help = "Display a one-based inclusive range such as 2:8, 5:, or -3:; repeat to combine ranges"
    )]
    ranges: Vec<Range>,
    #[arg(short = 's', long, help = "Collapse consecutive blank lines")]
    squeeze_blank: bool,
    #[arg(
        long,
        default_value_t = 1,
        help = "Keep this many consecutive blank lines when squeezing"
    )]
    squeeze_limit: usize,
    #[arg(long,value_name="WIDTH",value_parser=clap::value_parser!(u16).range(0..=256),help="Expand tab stops to WIDTH columns; zero keeps tab characters")]
    tabs: Option<u16>,
    #[arg(
        value_name = "FILE",
        help = "Read files in order; use - for standard input"
    )]
    files: Vec<PathBuf>,
}
struct Display<'a> {
    args: &'a Args,
    numbers: bool,
    color: bool,
    tabs: usize,
}
fn write_line(
    display: &Display<'_>,
    lexer: &mut Lexer,
    line: &[u8],
    lang: Language,
    out: &mut impl Write,
) -> io::Result<()> {
    if display.color {
        lexer.line(line, lang, out)
    } else {
        out.write_all(line)
    }
}
fn expand_tabs(line: &[u8], expanded: &mut Vec<u8>, width: usize) {
    expanded.clear();
    let mut col = 0usize;
    for &c in line {
        if c == b'\t' {
            let spaces = width.saturating_sub(col.checked_rem(width).unwrap_or_default());
            expanded.resize(expanded.len().saturating_add(spaces), b' ');
            col = col.saturating_add(spaces);
        } else {
            expanded.push(c);
            if c & 0xc0 != 0x80 {
                col = col.saturating_add(1);
            }
        }
    }
}
fn render_lines(
    display: &Display<'_>,
    mut input: impl BufRead,
    lang: Language,
    total: u64,
    out: &mut impl Write,
) -> io::Result<()> {
    let mut line = Vec::new();
    let mut expanded = Vec::new();
    let mut number = 0u64;
    let mut blanks = 0usize;
    let mut lexer = Lexer::default();
    loop {
        line.clear();
        if input.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        number = number.saturating_add(1);
        if !display.args.ranges.is_empty()
            && !display
                .args
                .ranges
                .iter()
                .any(|r| r.contains(number, total))
        {
            if display.color {
                lexer.line(&line, lang, &mut io::sink())?;
            }
            continue;
        }
        let body = line.strip_suffix(b"\n").unwrap_or(&line);
        let body = body.strip_suffix(b"\r").unwrap_or(body);
        if body.is_empty() {
            blanks = blanks.saturating_add(1);
        } else {
            blanks = 0;
        }
        if display.args.squeeze_blank && blanks > display.args.squeeze_limit {
            continue;
        }
        if display.numbers {
            write!(out, "{number:>4} ")?;
        }
        if display.tabs > 0 && body.contains(&b'\t') {
            expand_tabs(body, &mut expanded, display.tabs);
            write_line(display, &mut lexer, &expanded, lang, out)?;
        } else {
            write_line(display, &mut lexer, body, lang, out)?;
        }
        out.write_all(line.get(body.len()..).unwrap_or_default())?;
    }
    Ok(())
}
fn render(
    display: &Display<'_>,
    mut input: impl BufRead,
    lang: Language,
    out: &mut impl Write,
) -> io::Result<()> {
    if !display.numbers
        && (!display.color || lang == Language::Text)
        && display.args.ranges.is_empty()
        && !display.args.squeeze_blank
        && display.tabs == 0
    {
        io::copy(&mut input, out)?;
    } else if display.args.ranges.iter().any(Range::needs_length) {
        let mut content = Vec::new();
        input.read_to_end(&mut content)?;
        let total = u64::try_from(content.split_inclusive(|&c| c == b'\n').count())
            .map_err(io::Error::other)?;
        render_lines(display, content.as_slice(), lang, total, out)?;
    } else {
        render_lines(display, input, lang, 0, out)?;
    }
    Ok(())
}
fn show(args: &Args, terminal: bool, out: &mut impl Write) -> io::Result<ExitCode> {
    let display = Display {
        args,
        numbers: args.number
            || (args.plain == 0
                && args.style == Style::Numbers
                && args.decorations.enabled(terminal)),
        color: args.color.enabled(terminal),
        tabs: usize::from(args.tabs.unwrap_or_default()),
    };
    let mut stdin = io::stdin().lock();
    let standard = PathBuf::from("-");
    let files = if args.files.is_empty() {
        std::slice::from_ref(&standard)
    } else {
        args.files.as_slice()
    };
    let mut status = ExitCode::SUCCESS;
    for path in files {
        let lang = args.language.unwrap_or_else(|| Language::detect(path));
        if *path == standard {
            render(&display, &mut stdin, lang, out)?;
        } else {
            match File::open(path) {
                Ok(file) => render(&display, BufReader::new(file), lang, out)?,
                Err(error) => {
                    eprintln!("bat: {}: {error}", path.display());
                    status = ExitCode::FAILURE;
                }
            }
        }
    }
    out.flush()?;
    Ok(status)
}
fn pager() -> Option<Child> {
    Command::new("less")
        .args(["-R", "-F", "-X"])
        .stdin(Stdio::piped())
        .spawn()
        .ok()
}
fn run(args: &Args) -> io::Result<ExitCode> {
    let terminal = io::stdout().is_terminal();
    if args.plain < 2
        && args.paging.enabled(terminal)
        && let Some(mut child) = pager()
    {
        let input = child
            .stdin
            .take()
            .ok_or_else(|| io::Error::other("pager input is unavailable"))?;
        let result = show(args, terminal, &mut BufWriter::new(input));
        let status = child.wait()?;
        if !status.success() {
            return Ok(ExitCode::FAILURE);
        }
        return result;
    }
    show(args, terminal, &mut BufWriter::new(io::stdout().lock()))
}
fn main() -> ExitCode {
    Args::run(|| {
        run(&Args::parse()).unwrap_or_else(|error| {
            if error.kind() == io::ErrorKind::BrokenPipe {
                return ExitCode::SUCCESS;
            }
            eprintln!("bat: {error}");
            ExitCode::FAILURE
        })
    })
}
