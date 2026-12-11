use clap::Parser;
use cli_schema::Schema;
use std::{
    ffi::{OsStr, OsString},
    fs::File,
    io::{self, BufRead, BufReader},
    num::NonZeroUsize,
    os::unix::ffi::{OsStrExt, OsStringExt},
    process::{Command, ExitCode, Stdio},
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Cli {
    #[arg(
        short = '0',
        long,
        conflicts_with = "delimiter",
        help = "Separate input arguments with NUL"
    )]
    null: bool,
    #[arg(
        short = 'd',
        long,
        value_name = "CHAR",
        help = "Separate input arguments with a literal byte or escape"
    )]
    delimiter: Option<String>,
    #[arg(
        short = 'n',
        long,
        value_name = "COUNT",
        conflicts_with = "replace",
        help = "Maximum input arguments per invocation"
    )]
    max_args: Option<NonZeroUsize>,
    #[arg(
        short = 's',
        long,
        value_name = "SIZE",
        help = "Maximum command byte size, including argument terminators"
    )]
    max_chars: Option<NonZeroUsize>,
    #[arg(
        short = 'I',
        long,
        value_name = "TEXT",
        help = "Replace TEXT in command arguments, reading one item per line"
    )]
    replace: Option<OsString>,
    #[arg(short = 'r', long, help = "Skip execution when input is empty")]
    no_run_if_empty: bool,
    #[arg(
        short = 'a',
        long,
        value_name = "FILE",
        help = "Read argument records from FILE instead of stdin"
    )]
    arg_file: Option<OsString>,
    #[arg(
        trailing_var_arg = true,
        value_name = "COMMAND",
        help = "Executable and initial arguments (default: /bin/echo)"
    )]
    command: Vec<OsString>,
}

fn decode(value: &str) -> io::Result<u8> {
    match value.as_bytes() {
        [byte] => Ok(*byte),
        b"\\n" => Ok(b'\n'),
        b"\\t" => Ok(b'\t'),
        b"\\r" => Ok(b'\r'),
        b"\\0" => Ok(0),
        b"\\\\" => Ok(b'\\'),
        _ => value
            .strip_prefix("\\x")
            .and_then(|s| u8::from_str_radix(s, 16).ok())
            .ok_or_else(|| io::Error::other("expected one delimiter byte")),
    }
}

fn words(
    mut input: impl BufRead,
    literal: Option<u8>,
    by_line: bool,
    mut accept: impl FnMut(Vec<u8>) -> io::Result<bool>,
) -> io::Result<bool> {
    if let Some(sep) = literal {
        for record in input.split(sep) {
            if !accept(record?)? {
                return Ok(false);
            }
        }
        return Ok(true);
    }
    let mut record = Vec::new();
    let mut active = false;
    let mut quote = None;
    let mut escaped = false;
    loop {
        let bytes = input.fill_buf()?;
        if bytes.is_empty() {
            break;
        }
        for &byte in bytes {
            if escaped {
                record.push(byte);
                escaped = false;
                active = true;
                continue;
            }
            if let Some(mark) = quote {
                if byte == mark {
                    quote = None;
                } else if byte == b'\n' {
                    return Err(io::Error::other("unterminated quote"));
                } else {
                    record.push(byte);
                }
                continue;
            }
            match byte {
                b'\\' => {
                    escaped = true;
                    active = true;
                }
                b'\'' | b'"' => {
                    quote = Some(byte);
                    active = true;
                }
                b'\n' | b' ' | b'\t' if !by_line || byte == b'\n' => {
                    if active && !accept(std::mem::take(&mut record))? {
                        return Ok(false);
                    }
                    active = false;
                }
                b' ' | b'\t' if by_line && !active => {}
                _ => {
                    record.push(byte);
                    active = true;
                }
            }
        }
        let count = bytes.len();
        input.consume(count);
    }
    if quote.is_some() {
        return Err(io::Error::other("unterminated quote"));
    }
    if active {
        return accept(record);
    }
    Ok(true)
}

fn replace(source: &OsStr, pattern: &[u8], with: &[u8]) -> OsString {
    let mut out = Vec::new();
    let mut bytes = source.as_bytes();
    while let Some(index) = bytes
        .windows(pattern.len())
        .position(|window| window == pattern)
    {
        let (head, rest) = bytes.split_at(index);
        out.extend_from_slice(head);
        out.extend_from_slice(with);
        bytes = rest.strip_prefix(pattern).unwrap_or(rest);
    }
    out.extend_from_slice(bytes);
    OsString::from_vec(out)
}

fn execution_budget() -> usize {
    let Ok(Some(limit)) = nix::unistd::sysconf(nix::unistd::SysconfVar::ARG_MAX) else {
        return usize::MAX;
    };
    // POSIX reserves 2048 bytes beyond argv and the inherited environment.
    let bytes = std::env::vars_os().fold(
        2048_usize.saturating_add(size_of::<usize>()),
        |sum, (key, value)| {
            sum.saturating_add(key.as_bytes().len())
                .saturating_add(value.as_bytes().len())
                .saturating_add(2)
                .saturating_add(size_of::<usize>())
        },
    );
    usize::try_from(limit)
        .unwrap_or(usize::MAX)
        .saturating_sub(bytes)
}

fn run(
    name: &OsStr,
    initial: &[OsString],
    args: &[OsString],
    inherit_stdin: bool,
) -> io::Result<u8> {
    let mut command = Command::new(name);
    command.args(initial).args(args);
    if !inherit_stdin {
        command.stdin(Stdio::null());
    }
    Ok(match command.status() {
        Ok(status) if status.success() => 0,
        Ok(status) => match status.code() {
            Some(255) => 124,
            Some(_) => 123,
            None => 125,
        },
        Err(error) if error.kind() == io::ErrorKind::ArgumentListTooLong && !args.is_empty() => {
            if args.len() == 1 {
                return Err(error);
            }
            // exec rejected the entire batch before starting the child. Keep the
            // command's fixed arguments intact on each attempt and preserve order.
            let (left, right) = args.split_at(args.len() / 2);
            let first = run(name, initial, left, inherit_stdin)?;
            if first >= 124 {
                first
            } else {
                first.max(run(name, initial, right, inherit_stdin)?)
            }
        }
        Err(error) => {
            eprintln!("xargs: {}: {error}", name.to_string_lossy());
            if error.kind() == io::ErrorKind::NotFound {
                127
            } else {
                126
            }
        }
    })
}

impl Cli {
    fn execute(&self) -> io::Result<u8> {
        let (name, initial) = self.command.split_first().map_or_else(
            || (OsStr::new("/bin/echo"), &[][..]),
            |(name, args)| (name.as_os_str(), args),
        );
        let base = initial
            .iter()
            .fold(name.as_bytes().len().saturating_add(1), |n, v| {
                n.saturating_add(v.as_bytes().len()).saturating_add(1)
            });
        let limit = self.max_chars.map_or(131_072, NonZeroUsize::get);
        if base > limit {
            return Err(io::Error::other(
                "initial arguments exceed the command size limit",
            ));
        }
        let replacement = self.replace.as_deref().map(OsStrExt::as_bytes);
        if replacement == Some(&[][..]) {
            return Err(io::Error::other("empty replacement string"));
        }
        let literal = if self.null {
            Some(0)
        } else {
            self.delimiter.as_deref().map(decode).transpose()?
        };
        let mut input: Box<dyn BufRead> = match &self.arg_file {
            Some(path) => Box::new(BufReader::new(File::open(path)?)),
            None => Box::new(io::stdin().lock()),
        };
        let mut status = 0;
        let mut executed = false;
        let mut args = Vec::new();
        let mut size = base;
        let exec_limit = execution_budget();
        let mut execute = |fixed: &[OsString], items: &[OsString]| -> io::Result<bool> {
            let code = run(name, fixed, items, self.arg_file.is_some())?;
            if code != 0 {
                status = code;
            }
            executed = true;
            Ok(code < 124)
        };
        let proceed = words(&mut input, literal, replacement.is_some(), |item| {
            if let Some(pattern) = replacement {
                let replaced: Vec<_> = initial.iter().map(|s| replace(s, pattern, &item)).collect();
                let bytes = replaced
                    .iter()
                    .fold(name.as_bytes().len().saturating_add(1), |n, v| {
                        n.saturating_add(v.as_bytes().len()).saturating_add(1)
                    });
                if bytes > limit {
                    return Err(io::Error::other("expanded command exceeds size limit"));
                }
                return execute(&replaced, &[]);
            }
            let added = item.len().saturating_add(1);
            if base.saturating_add(added) > limit {
                return Err(io::Error::other(
                    "one argument exceeds the command size limit",
                ));
            }
            let next_size = size.saturating_add(added);
            // Count argv[0], the new item and the terminating null pointer.
            let pointers = initial.len().saturating_add(args.len()).saturating_add(3);
            let exec_size = next_size.saturating_add(pointers.saturating_mul(size_of::<usize>()));
            if !args.is_empty() && (next_size > limit || exec_size > exec_limit) {
                if !execute(initial, &args)? {
                    return Ok(false);
                }
                args.clear();
                size = base;
            }
            size = size.saturating_add(added);
            args.push(OsString::from_vec(item));
            if self.max_args.is_some_and(|n| args.len() >= n.get()) {
                if !execute(initial, &args)? {
                    return Ok(false);
                }
                args.clear();
                size = base;
            }
            Ok(true)
        })?;
        if proceed
            && (!args.is_empty() || (!executed && !self.no_run_if_empty && replacement.is_none()))
        {
            let code = run(name, initial, &args, self.arg_file.is_some())?;
            if code != 0 {
                status = code;
            }
        }
        Ok(status)
    }
}

fn main() -> ExitCode {
    Cli::run(|| match Cli::parse().execute() {
        Ok(status) => ExitCode::from(status),
        Err(error) => {
            eprintln!("xargs: {error}");
            ExitCode::FAILURE
        }
    })
}
