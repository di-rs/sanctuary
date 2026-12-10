mod program;
use clap::Parser;
use cli_schema::Schema;
use program::{Phase, Record};
use regex::Regex;
use std::{
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'F',
        value_name = "SEPARATOR",
        help = "Set the input field separator"
    )]
    separator: Option<String>,
    #[arg(short='v',value_name="NAME=VALUE",help="Set FS or OFS",action=clap::ArgAction::Append)]
    assignments: Vec<String>,
    #[arg(help = "Record selection and print actions")]
    program: String,
    #[arg(help = "Input files in order; - reads standard input")]
    files: Vec<PathBuf>,
}

enum Split {
    Space,
    Literal(char),
    Regex(Regex),
}

impl Split {
    fn new(separator: &str) -> io::Result<Self> {
        match separator {
            " " => Ok(Self::Space),
            "" => Err(io::Error::other("empty field separator is unsupported")),
            _ => {
                if let Some(c) = separator
                    .chars()
                    .next()
                    .filter(|c| c.len_utf8() == separator.len())
                {
                    return Ok(Self::Literal(c));
                }
                let regex = Regex::new(separator).map_err(io::Error::other)?;
                if regex.is_match("") {
                    return Err(io::Error::other("field separator must consume input"));
                }
                Ok(Self::Regex(regex))
            }
        }
    }
    fn fields<'a>(&self, line: &'a str) -> Vec<&'a str> {
        if line.is_empty() {
            return Vec::new();
        }
        match self {
            Self::Space => line.split([' ', '\t']).filter(|s| !s.is_empty()).collect(),
            Self::Literal(c) => line.split(*c).collect(),
            Self::Regex(r) => r.split(line).collect(),
        }
    }
}

fn run(args: Args) -> io::Result<()> {
    let rules = program::parse(&args.program)?;
    let (mut input, mut output) = (String::from(" "), String::from(" "));
    for item in args.assignments {
        match item.split_once('=') {
            Some(("FS", s)) => s.clone_into(&mut input),
            Some(("OFS", s)) => s.clone_into(&mut output),
            _ => return Err(io::Error::other("expected -v FS=value or -v OFS=value")),
        }
    }
    let splitter = Split::new(args.separator.as_deref().unwrap_or(&input))?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    let mut line = String::new();
    let mut previous = String::new();
    let (mut nr, mut fnr) = (0, 0);
    program::emit(
        &rules,
        Phase::Begin,
        &Record {
            text: "",
            fields: vec![],
            nr,
            fnr,
        },
        &output,
        &mut out,
    )?;
    if !rules.iter().any(program::Rule::needs_input) {
        return out.flush();
    }
    cli_input::for_each(&args.files, |reader| {
        fnr = 0;
        loop {
            line.clear();
            if reader.read_line(&mut line)? == 0 {
                break;
            }
            if line.ends_with('\n') {
                line.pop();
            }
            nr = nr.saturating_add(1);
            fnr = fnr.saturating_add(1);
            let fields = splitter.fields(&line);
            program::emit(
                &rules,
                Phase::Record,
                &Record {
                    text: &line,
                    fields,
                    nr,
                    fnr,
                },
                &output,
                &mut out,
            )?;
            std::mem::swap(&mut previous, &mut line);
        }
        Ok(())
    })?;
    program::emit(
        &rules,
        Phase::End,
        &Record {
            text: &previous,
            fields: splitter.fields(&previous),
            nr,
            fnr,
        },
        &output,
        &mut out,
    )?;
    out.flush()
}

fn main() -> ExitCode {
    Args::run(|| match run(Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("awk: {e}");
            ExitCode::from(2)
        }
    })
}
