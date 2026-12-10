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

fn quote(bytes: &[u8], result: &mut Vec<u8>) {
    result.push(b'\'');
    for &byte in bytes {
        if byte == b'\'' {
            result.extend_from_slice(br"'\''");
        } else {
            result.push(byte);
        }
    }
    result.push(b'\'');
}

fn stem(path: &[u8]) -> &[u8] {
    let Some(dot) = path.iter().rposition(|&byte| byte == b'.') else {
        return path;
    };
    let (prefix, suffix) = path.split_at(dot);
    if suffix.len() > 1 && !suffix.contains(&b'/') {
        prefix
    } else {
        path
    }
}

fn argument(template: &[u8], value: &[u8], id: usize) -> OsString {
    if template.is_empty() {
        return OsString::from_vec(value.to_vec());
    }
    let name = value
        .rsplit(|&byte| byte == b'/')
        .next()
        .unwrap_or_default();
    let directory = std::path::Path::new(OsStr::from_bytes(value))
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map_or(b".".as_slice(), |p| p.as_os_str().as_bytes());
    let number = id.to_string();
    let substitutions = [
        (b"{}".as_slice(), value),
        (b"{/}", name),
        (b"{.}", stem(value)),
        (b"{/.}", stem(name)),
        (b"{//}", directory),
        (b"{#}", number.as_bytes()),
    ];
    let mut remaining = template;
    let mut result = Vec::new();
    let mut replaced = false;
    while let Some((&first, rest)) = remaining.split_first() {
        if first == b'{'
            && let Some((key, replacement)) = substitutions
                .iter()
                .find(|(key, _)| remaining.starts_with(key))
        {
            quote(replacement, &mut result);
            remaining = remaining.strip_prefix(*key).unwrap_or_default();
            replaced = true;
        } else {
            result.push(first);
            remaining = rest;
        }
    }
    if !replaced {
        result.push(b' ');
        quote(value, &mut result);
    }
    OsString::from_vec(result)
}

struct Output {
    stdout: File,
    stderr: File,
    failed: bool,
}

impl Output {
    fn run(shell: &OsStr, command: &OsStr) -> io::Result<Self> {
        let stdout = tempfile::tempfile()?;
        let stderr = tempfile::tempfile()?;
        let status = Command::new(shell)
            .arg("-c")
            .arg(command)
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
                    Output::run(&shell, &argument(&command, &value, index.saturating_add(1)))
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
