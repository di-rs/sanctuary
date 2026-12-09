use clap::Parser;
use cli_schema::Schema;
use std::{
    cmp::Ordering,
    ffi::OsString,
    fs::File,
    io::{self, BufRead, BufReader, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short = 'd', long, help = "Compare only ASCII alphanumeric characters")]
    alphanum: bool,
    #[arg(short = 'f', long, help = "Ignore ASCII letter case")]
    ignore_case: bool,
    #[arg(
        short = 't',
        long,
        value_name = "CHAR",
        help = "Stop the prefix after this character, including the character"
    )]
    terminate: Option<char>,
    #[arg(
        value_name = "PREFIX",
        help = "Initial characters of matching dictionary entries"
    )]
    prefix: OsString,
    #[arg(
        value_name = "FILE",
        help = "Sorted dictionary, default /usr/share/dict/words"
    )]
    file: Option<PathBuf>,
}

fn normalized(bytes: &[u8], dictionary: bool, fold: bool) -> impl Iterator<Item = u8> {
    bytes
        .iter()
        .copied()
        .filter(move |byte| !dictionary || byte.is_ascii_alphanumeric())
        .map(move |byte| {
            if fold {
                byte.to_ascii_lowercase()
            } else {
                byte
            }
        })
}

fn search(args: &Args, path: &Path, output: &mut impl Write) -> io::Result<bool> {
    let default = args.file.is_none();
    let dictionary = args.alphanum || default;
    let fold = args.ignore_case || default;
    let mut prefix = args.prefix.as_encoded_bytes();
    if let Some(ch) = args.terminate {
        let mut buffer = [0; 4];
        let term = ch.encode_utf8(&mut buffer).as_bytes();
        if let Some(end) = prefix.windows(term.len()).position(|part| part == term) {
            prefix = prefix
                .get(..end.saturating_add(term.len()))
                .unwrap_or(prefix);
        }
    }
    let key: Vec<_> = normalized(prefix, dictionary, fold).collect();
    let compare = |line: &[u8]| {
        normalized(line.strip_suffix(b"\n").unwrap_or(line), dictionary, fold)
            .take(key.len())
            .cmp(key.iter().copied())
    };
    let file = File::open(path)?;
    let mut high = file.metadata()?.len();
    let mut reader = BufReader::new(file);
    let mut low = 0_u64;
    let mut line = Vec::new();
    while low < high {
        let middle = low.midpoint(high);
        let position = if middle == low {
            reader.seek(SeekFrom::Start(low))?
        } else {
            reader.seek(SeekFrom::Start(middle.saturating_sub(1)))?;
            reader.skip_until(b'\n')?;
            reader.stream_position()?
        };
        if position >= high {
            high = middle;
            continue;
        }
        line.clear();
        let length = reader.read_until(b'\n', &mut line)?;
        if length == 0 {
            break;
        }
        if compare(&line) == Ordering::Less {
            low = reader.stream_position()?;
        } else if position == low {
            break;
        } else {
            high = middle;
        }
    }
    reader.seek(SeekFrom::Start(low))?;
    let mut matched = false;
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        match compare(&line) {
            Ordering::Less => {}
            Ordering::Greater => break,
            Ordering::Equal => {
                output.write_all(&line)?;
                if !line.ends_with(b"\n") {
                    output.write_all(b"\n")?;
                }
                matched = true;
            }
        }
    }
    Ok(matched)
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let path = args
            .file
            .as_deref()
            .unwrap_or_else(|| Path::new("/usr/share/dict/words"));
        let mut output = io::BufWriter::new(io::stdout().lock());
        let status = match search(&args, path, &mut output) {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::FAILURE,
            Err(error) => {
                eprintln!("look: {}: {error}", path.display());
                ExitCode::from(2)
            }
        };
        output.flush()?;
        Ok(status)
    })
}
