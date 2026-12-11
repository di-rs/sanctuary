use clap::Parser;
use cli_schema::Schema;
use std::{
    ffi::{OsStr, OsString},
    fs::File,
    io::{self, BufRead, BufReader, Seek},
    num::NonZeroUsize,
    os::{
        fd::AsFd,
        unix::ffi::{OsStrExt, OsStringExt},
    },
    process::{Command, ExitCode, Stdio},
    sync::{Condvar, Mutex, PoisonError},
    thread,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'j',
        long,
        value_name = "N",
        help = "Maximum simultaneous local jobs"
    )]
    jobs: Option<NonZeroUsize>,
    #[arg(short = 'k', long, help = "Emit job output in input order")]
    keep_order: bool,
    #[arg(short = '0', long, help = "Read NUL-delimited records from stdin")]
    null: bool,
    #[arg(
        trailing_var_arg = true,
        value_name = "TEMPLATE [::: ITEM...]",
        help = "Shell command followed by optional literal input records"
    )]
    words: Vec<OsString>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ShellSyntax {
    Bourne,
    Csh,
    Fish,
}

impl ShellSyntax {
    fn for_shell(shell: &OsStr) -> Self {
        match std::path::Path::new(shell)
            .file_name()
            .and_then(OsStr::to_str)
        {
            Some("csh" | "tcsh") => Self::Csh,
            Some("fish") => Self::Fish,
            _ => Self::Bourne,
        }
    }

    fn bind(self, prefix: &str, bindings: &[(&str, &[u8])]) -> String {
        let lines = (1..)
            .zip(bindings)
            .map(|(index, (name, _))| match self {
                Self::Bourne => format!("{prefix}{name}=\"${index}\""),
                Self::Csh => format!("set {prefix}{name} = $argv[{index}]:q"),
                Self::Fish => format!("set --local --unexport {prefix}{name} \"$argv[{index}]\""),
            })
            .collect::<Vec<_>>()
            .join("\n");
        match self {
            // Preserve allexport without exporting the job's shell-local values.
            Self::Bourne => format!(
                "case $- in *a*) set +a\n{lines}\nset -a;;\n*)\n{lines}\n;;\nesac\nset --\n"
            ),
            Self::Csh => format!("{lines}\nset argv = ()\n"),
            Self::Fish => format!("{lines}\nset --local argv\n"),
        }
    }
}

struct ShellWords {
    quote: Option<u8>,
    groups: Vec<(u8, Option<u8>)>,
    word_start: bool,
}

impl ShellWords {
    const fn new() -> Self {
        Self {
            quote: None,
            groups: Vec::new(),
            word_start: true,
        }
    }

    fn control<'a>(&mut self, text: &'a [u8], syntax: ShellSyntax) -> Option<(&'a [u8], &'a [u8])> {
        let &first = text.first()?;
        if self.quote.is_none() && self.word_start && first == b'#' {
            let comment = text.split_inclusive(|&byte| byte == b'\n').next()?;
            return Some((comment, text.strip_prefix(comment)?));
        }
        if self.quote == Some(b'\'') {
            return None;
        }
        if self.quote.is_none() && self.groups.last().is_some_and(|(end, _)| *end == first) {
            self.quote = self.groups.pop()?.1;
            self.word_start = false;
            return text.split_at_checked(1);
        }
        let (length, end) = if text.starts_with(b"$(") {
            (2, b')')
        } else if (first == b'(' && self.quote.is_none())
            || (first == b'`' && syntax != ShellSyntax::Fish)
        {
            (1, if first == b'(' { b')' } else { b'`' })
        } else {
            return None;
        };
        self.groups.push((end, self.quote.take()));
        self.word_start = true;
        text.split_at_checked(length)
    }

    fn ordinary(&mut self, byte: u8) {
        if self.quote == Some(byte) {
            self.quote = None;
        } else if self.quote.is_none() && matches!(byte, b'\'' | b'"') {
            self.quote = Some(byte);
        }
        self.word_start =
            self.quote.is_none() && (byte.is_ascii_whitespace() || b";|&<>".contains(&byte));
    }
}

fn variable_prefix(template: &[u8]) -> String {
    let mut prefix = String::from("_sanctuary_parallel_");
    while template
        .windows(prefix.len())
        .any(|part| part == prefix.as_bytes())
        || std::env::vars_os().any(|(name, _)| name.as_bytes().starts_with(prefix.as_bytes()))
    {
        prefix.push('_');
    }
    prefix
}

fn variable(word: &mut Vec<u8>, name: &str, surrounding_quote: Option<u8>, syntax: ShellSyntax) {
    word.extend(surrounding_quote);
    word.extend_from_slice(b"\"$");
    word.extend_from_slice(name.as_bytes());
    if syntax == ShellSyntax::Csh {
        word.extend_from_slice(b":q");
    }
    word.push(b'"');
    word.extend(surrounding_quote);
}

fn stem(path: &[u8]) -> &[u8] {
    let Some(dot) = path.iter().rposition(|&byte| byte == b'.') else {
        return path;
    };
    let (prefix, suffix) = path.split_at(dot);
    if suffix.contains(&b'/') { path } else { prefix }
}

fn job(shell: &OsStr, template: &[u8], prefix: &str, value: &[u8], id: usize) -> Command {
    let mut process = Command::new(shell);
    process.arg("-c");
    if template.is_empty() {
        process.arg(OsStr::from_bytes(value));
        return process;
    }
    let name = value
        .rsplit(|&byte| byte == b'/')
        .next()
        .unwrap_or_default();
    let directory = dirname::dirname(value);
    let number = id.to_string();
    let syntax = ShellSyntax::for_shell(shell);
    let item = "item";
    let substitutions = [
        (b"{}".as_slice(), item, value),
        (b"{/}", "name", name),
        (b"{.}", "stem", stem(value)),
        (b"{/.}", "name_stem", stem(name)),
        (b"{//}", "dir", directory),
        (b"{#}", "number", number.as_bytes()),
    ];
    let mut remaining = template;
    let mut result = Vec::new();
    let mut words = ShellWords::new();
    let mut bindings = Vec::new();
    while let Some((&first, rest)) = remaining.split_first() {
        if let Some((control, tail)) = words.control(remaining, syntax) {
            result.extend_from_slice(control);
            remaining = tail;
            continue;
        }
        if first == b'{'
            && let Some((tail, name, replacement)) =
                substitutions.iter().find_map(|&(key, name, replacement)| {
                    remaining
                        .strip_prefix(key)
                        .map(|tail| (tail, name, replacement))
                })
        {
            variable(&mut result, &format!("{prefix}{name}"), words.quote, syntax);
            if !bindings.iter().any(|&(suffix, _)| suffix == name) {
                bindings.push((name, replacement));
            }
            remaining = tail;
            words.word_start = false;
            continue;
        }
        if first == b'\\'
            && let Some((&next, tail)) = rest.split_first()
        {
            let escaped = match words.quote {
                None => true,
                Some(b'"') => matches!(next, b'"' | b'\\' | b'$' | b'`' | b'\n'),
                _ => syntax == ShellSyntax::Fish && matches!(next, b'\'' | b'\\'),
            };
            if escaped {
                result.extend_from_slice(&[first, next]);
                remaining = tail;
                words.word_start = false;
                continue;
            }
            // Preserve a literal backslash when closing the quote to insert a variable.
            if (syntax == ShellSyntax::Fish
                || (syntax == ShellSyntax::Bourne && words.quote == Some(b'"')))
                && substitutions
                    .iter()
                    .any(|(key, _, _)| rest.starts_with(key))
            {
                result.push(b'\\');
            }
        }
        words.ordinary(first);
        result.push(first);
        remaining = rest;
    }
    if bindings.is_empty() {
        result.push(b' ');
        variable(&mut result, &format!("{prefix}{item}"), None, syntax);
        bindings.push((item, value));
    }
    let mut program = syntax.bind(prefix, &bindings).into_bytes();
    program.extend(result);
    process.arg(OsString::from_vec(program));
    if syntax == ShellSyntax::Bourne {
        process.arg(shell);
    }
    process.args(
        bindings
            .into_iter()
            .map(|(_, data)| OsStr::from_bytes(data)),
    );
    process
}

struct Output {
    stdout: File,
    stderr: File,
    failed: bool,
}

impl Output {
    fn run(mut command: Command) -> io::Result<Self> {
        let stdout = tempfile::tempfile()?;
        let stderr = tempfile::tempfile()?;
        let status = command
            .stdin(Stdio::null())
            .stdout(stdout.try_clone()?)
            .stderr(stderr.try_clone()?)
            .status()?;
        Ok(Self {
            stdout,
            stderr,
            failed: !status.success(),
        })
    }

    fn emit(mut self) -> io::Result<bool> {
        self.stdout.rewind()?;
        self.stderr.rewind()?;
        io::copy(&mut self.stdout, &mut io::stdout().lock())?;
        io::copy(&mut self.stderr, &mut io::stderr().lock())?;
        Ok(self.failed)
    }
}

type Items<'a> = Box<dyn Iterator<Item = io::Result<Vec<u8>>> + Send + 'a>;

fn execute(args: &Args) -> io::Result<u8> {
    let mut parts = args.words.split(|word| word == ":::");
    let template = parts.next().unwrap_or_default();
    if template.iter().any(|word| word == "::::") {
        return Err(io::Error::other("file argument sources are unsupported"));
    }
    let listed = parts.next();
    if parts.next().is_some() {
        return Err(io::Error::other("expected one input source"));
    }
    let workers = args.jobs.map_or_else(
        || thread::available_parallelism().map_or(1, NonZeroUsize::get),
        NonZeroUsize::get,
    );
    let workers = listed.map_or(workers, |list| workers.min(list.len()));
    let items: Items = if let Some(list) = listed {
        Box::new(list.iter().map(|word| Ok(word.as_bytes().to_vec())))
    } else {
        Box::new(
            BufReader::new(File::from(io::stdin().as_fd().try_clone_to_owned()?))
                .split(if args.null { 0 } else { b'\n' }),
        )
    };
    let mut command = Vec::new();
    for word in template {
        if !command.is_empty() {
            command.push(b' ');
        }
        command.extend_from_slice(word.as_bytes());
    }
    let shell = std::env::var_os("PARALLEL_SHELL")
        .or_else(|| std::env::var_os("SHELL"))
        .unwrap_or_else(|| "/bin/sh".into());
    let prefix = variable_prefix(&command);
    let input = Mutex::new(items.enumerate());
    let cursor = Mutex::new(0usize);
    let ready = Condvar::new();
    thread::scope(|scope| {
        let work = || -> io::Result<u8> {
            let mut failures = 0u8;
            loop {
                let next = input.lock().unwrap_or_else(PoisonError::into_inner).next();
                let Some((index, record)) = next else { break };
                let result = record.and_then(|value| {
                    Output::run(job(
                        &shell,
                        &command,
                        &prefix,
                        &value,
                        index.saturating_add(1),
                    ))
                });
                let next_index = cursor.lock().unwrap_or_else(PoisonError::into_inner);
                let mut next_index = ready
                    .wait_while(next_index, |current| args.keep_order && *current != index)
                    .unwrap_or_else(PoisonError::into_inner);
                let emitted = result.and_then(Output::emit);
                *next_index = next_index.saturating_add(1);
                ready.notify_all();
                drop(next_index);
                if emitted? {
                    failures = failures.saturating_add(1);
                }
            }
            Ok(failures)
        };
        let threads: io::Result<Vec<_>> = (0..workers)
            .map(|_| thread::Builder::new().spawn_scoped(scope, work))
            .collect();
        threads?.into_iter().try_fold(0u8, |failed, worker| {
            let count = worker
                .join()
                .map_err(|_| io::Error::other("worker panicked"))??;
            Ok(failed.saturating_add(count).min(101))
        })
    })
}

fn main() -> ExitCode {
    Args::run(|| match execute(&Args::parse()) {
        Ok(status) => ExitCode::from(status),
        Err(error) => {
            eprintln!("parallel: {error}");
            ExitCode::from(255)
        }
    })
}
