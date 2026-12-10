mod charset;
use charset::{Charset, Step};
use clap::Parser;
use cli_schema::Schema;
use std::{
    env,
    io::{self, BufRead, Write},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'f',
        long = "from-code",
        value_name = "ENCODING",
        help = "Input encoding (default: locale codeset)"
    )]
    from: Option<String>,
    #[arg(
        short = 't',
        long = "to-code",
        value_name = "ENCODING",
        help = "Output encoding (default: locale codeset)"
    )]
    to: Option<String>,
    #[arg(short = 'c', help = "Discard invalid or unrepresentable characters")]
    omit: bool,
    #[arg(short = 'l', long, help = "List supported encodings")]
    list: bool,
    #[arg(
        value_name = "FILE",
        help = "Read files in order, or standard input with no files or a dash"
    )]
    files: Vec<PathBuf>,
}

fn locale_encoding() -> String {
    let lang = ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .filter_map(|k| env::var(k).ok())
        .find(|s| !s.is_empty())
        .unwrap_or_else(|| "C".to_owned());
    let locale = lang.split('@').next().unwrap_or(&lang);
    locale.split_once('.').map_or_else(
        || {
            if matches!(locale, "C" | "POSIX") {
                "ASCII".to_owned()
            } else {
                "UTF-8".to_owned()
            }
        },
        |(_, charset)| charset.to_owned(),
    )
}

fn convert(
    input: &mut dyn BufRead,
    output: &mut impl Write,
    source: Charset,
    target: Charset,
    omit: bool,
) -> io::Result<()> {
    let mut bytes = Vec::with_capacity(8196);
    let mut encoded = Vec::with_capacity(8192);
    let mut offset = 0usize;
    loop {
        let chunk = input.fill_buf()?;
        let count = chunk.len();
        bytes.extend_from_slice(chunk);
        input.consume(count);
        let mut rest = bytes.as_slice();
        if source.ascii_compatible() && target.ascii_compatible() && rest.is_ascii() {
            output.write_all(rest)?;
            offset = offset.saturating_add(rest.len());
            rest = &[];
        }
        while !rest.is_empty() {
            let (used, success) = match source.decode(rest) {
                Step::Scalar(c, used) => (used, target.encode(c, &mut encoded)),
                Step::Invalid(used) => (used, false),
                Step::Incomplete if count != 0 => break,
                Step::Incomplete => {
                    output.write_all(&encoded)?;
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "incomplete character or shift sequence at end of buffer",
                    ));
                }
            };
            if !success && !omit {
                output.write_all(&encoded)?;
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("illegal input sequence at position {offset}"),
                ));
            }
            offset = offset.saturating_add(used);
            rest = rest.get(used..).unwrap_or_default();
        }
        output.write_all(&encoded)?;
        encoded.clear();
        let consumed = bytes.len().saturating_sub(rest.len());
        bytes.drain(..consumed);
        if count == 0 {
            return Ok(());
        }
    }
}

fn run(args: &Args, output: &mut impl Write) -> io::Result<ExitCode> {
    if args.list {
        for name in charset::NAMES {
            writeln!(output, "{name}//")?;
        }
        return Ok(ExitCode::SUCCESS);
    }
    let default = locale_encoding();
    let parse = |name: &str| {
        Charset::parse(name).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("unsupported encoding '{name}'"),
            )
        })
    };
    let source = parse(args.from.as_deref().unwrap_or(&default))?;
    let target = parse(args.to.as_deref().unwrap_or(&default))?;
    cli_input::for_each(&args.files, |input| {
        convert(input, output, source, target, args.omit)
    })?;
    Ok(ExitCode::SUCCESS)
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let mut output = io::BufWriter::new(io::stdout().lock());
        let status = run(&Args::parse(), &mut output).unwrap_or_else(|e| {
            eprintln!("iconv: {e}");
            ExitCode::FAILURE
        });
        output.flush()?;
        Ok(status)
    })
}
