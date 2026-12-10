use clap::{Parser, ValueEnum};
use cli_schema::Schema;
use std::{
    collections::BTreeMap,
    env,
    ffi::OsString,
    io::{self, Write},
    os::unix::ffi::OsStrExt,
    process::ExitCode,
};

#[derive(Clone, Copy, ValueEnum)]
enum Shell {
    Sh,
    Bash,
    Csh,
    Tcsh,
}

#[derive(Parser, Schema)]
#[command(version, about)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "The flags represent separate getopt control options"
)]
struct Args {
    #[arg(
        short = 'o',
        long = "options",
        allow_hyphen_values = true,
        value_name = "SHORTOPTS",
        help = "Short option specification"
    )]
    short: Option<OsString>,
    #[arg(
        short = 'l',
        long = "longoptions",
        visible_alias = "long",
        value_name = "LONGOPTS",
        help = "Comma-separated long option names with optional argument markers"
    )]
    long: Vec<OsString>,
    #[arg(short = 'a', long, help = "Allow long options beginning with one dash")]
    alternative: bool,
    #[arg(
        short = 's',
        long,
        value_enum,
        default_value = "bash",
        help = "Shell quoting dialect"
    )]
    shell: Shell,
    #[arg(
        short = 'n',
        long,
        value_name = "NAME",
        help = "Name to use in diagnostics"
    )]
    name: Option<String>,
    #[arg(short = 'q', long, help = "Suppress operand diagnostics")]
    quiet: bool,
    #[arg(
        short = 'Q',
        long = "quiet-output",
        help = "Suppress normalized output"
    )]
    quiet_output: bool,
    #[arg(short = 'u', long, help = "Print argument values without quoting")]
    unquoted: bool,
    #[arg(
        short = 'T',
        long,
        help = "Report enhanced-getopt capability with exit status 4"
    )]
    test: bool,
    #[arg(
        trailing_var_arg = true,
        allow_hyphen_values = true,
        value_name = "ARG",
        help = "Original arguments to normalize, normally following --"
    )]
    operands: Vec<OsString>,
}

#[derive(Clone, Copy)]
enum Value {
    None,
    Required,
    Optional,
}

const fn arity(colons: usize) -> Value {
    match colons {
        0 => Value::None,
        1 => Value::Required,
        _ => Value::Optional,
    }
}

struct Spec {
    short: BTreeMap<u8, Value>,
    long: BTreeMap<Vec<u8>, Value>,
    ordered: bool,
    stop: bool,
}

impl Spec {
    fn new(text: &[u8], names: &[OsString]) -> io::Result<Self> {
        let ordered = text.starts_with(b"-");
        let stop = text.starts_with(b"+") || env::var_os("POSIXLY_CORRECT").is_some() && !ordered;
        let text = if ordered || text.starts_with(b"+") {
            text.get(1..).unwrap_or_default()
        } else {
            text
        };
        let mut short = BTreeMap::new();
        let mut bytes = text.iter().copied().filter(|b| *b != 0).peekable();
        while let Some(letter) = bytes.next() {
            if letter == b':' {
                continue;
            }
            let mut n = 0_usize;
            while bytes.next_if_eq(&b':').is_some() {
                n = n.saturating_add(1);
            }
            short.insert(letter, arity(n));
        }
        let mut long = BTreeMap::new();
        for spec in names {
            for item in spec
                .as_bytes()
                .split(|b| *b == b',' || b.is_ascii_whitespace())
                .filter(|s| !s.is_empty())
            {
                let length = item
                    .iter()
                    .rposition(|b| *b != b':')
                    .map_or(0, |i| i.saturating_add(1));
                let (name, suffix) = item.split_at(length);
                if name.is_empty() || suffix.len() > 2 || name.contains(&b'=') {
                    return Err(io::Error::other("invalid long option declaration"));
                }
                long.insert(name.to_vec(), arity(suffix.len()));
            }
        }
        Ok(Self {
            short,
            long,
            ordered,
            stop,
        })
    }
}

fn quoted(buf: &mut Vec<u8>, value: &[u8], shell: Shell, raw: bool) {
    buf.push(b' ');
    if raw {
        buf.extend_from_slice(value);
        return;
    }
    let csh = matches!(shell, Shell::Csh | Shell::Tcsh);
    buf.push(b'\'');
    for &c in value {
        match c {
            b'\'' => buf.extend_from_slice(b"'\\''"),
            b'\n' if csh => buf.extend_from_slice(b"\\n"),
            b'\\' if csh => buf.extend_from_slice(b"\\\\"),
            ch if csh && (ch == b'!' || ch.is_ascii_whitespace() || ch == 11) => {
                buf.extend_from_slice(&[b'\'', b'\\', ch, b'\'']);
            }
            _ => buf.push(c),
        }
    }
    buf.push(b'\'');
}

struct Output<'a> {
    config: &'a Args,
    bytes: Vec<u8>,
    raw: bool,
    failed: bool,
}

impl Output<'_> {
    fn error(&mut self, message: &str, value: &[u8]) {
        self.failed = true;
        if !self.config.quiet {
            eprintln!(
                "{}: {message}: {}",
                self.config.name.as_deref().unwrap_or("getopt"),
                String::from_utf8_lossy(value)
            );
        }
    }
    fn option(&mut self, name: &[u8], long: bool, value: Option<&[u8]>) {
        self.bytes
            .extend_from_slice(if long { b" --" } else { b" -" });
        self.bytes.extend_from_slice(name);
        if let Some(value) = value {
            quoted(&mut self.bytes, value, self.config.shell, self.raw);
        }
    }

    fn long<'a>(
        &mut self,
        spec: &Spec,
        word: &'a [u8],
        input: &mut impl Iterator<Item = &'a OsString>,
        explicit: bool,
    ) -> bool {
        let split = word.iter().position(|b| *b == b'=');
        let (name, attached) = split.map_or((word, None), |i| {
            let (a, b) = word.split_at(i);
            (a, b.strip_prefix(b"="))
        });
        let mut matches = spec.long.iter().filter(|(s, _)| s.starts_with(name));
        let selected = if let Some(exact) = spec.long.get_key_value(name) {
            Some(exact)
        } else {
            let first = matches.next();
            if first.is_some() && matches.next().is_some() {
                self.error("ambiguous option", name);
                return true;
            }
            first
        };
        let Some((canonical, kind)) = selected else {
            if explicit {
                self.error("unknown option", name);
            }
            return explicit;
        };
        match kind {
            Value::None if attached.is_some() => self.error("option takes no argument", name),
            Value::None => self.option(canonical, true, None),
            Value::Optional => self.option(canonical, true, Some(attached.unwrap_or_default())),
            Value::Required => {
                if let Some(value) = attached.or_else(|| input.next().map(|s| s.as_bytes())) {
                    self.option(canonical, true, Some(value));
                } else {
                    self.error("option requires an argument", name);
                }
            }
        }
        true
    }

    fn shorts<'a>(
        &mut self,
        spec: &Spec,
        mut text: &'a [u8],
        input: &mut impl Iterator<Item = &'a OsString>,
    ) {
        while let Some((&letter, tail)) = text.split_first() {
            let name = [letter];
            text = tail;
            match spec.short.get(&letter) {
                None => self.error("invalid option", &name),
                Some(Value::None) => self.option(&name, false, None),
                Some(kind) => {
                    let value = if !text.is_empty() || matches!(kind, Value::Optional) {
                        Some(text)
                    } else {
                        input.next().map(|s| s.as_bytes())
                    };
                    if let Some(value) = value {
                        self.option(&name, false, Some(value));
                    } else {
                        self.error("option requires an argument", &name);
                    }
                    break;
                }
            }
        }
    }

    fn parse(&mut self, spec: &Spec, operands: &[OsString]) {
        let mut trailing = Vec::new();
        let mut input = operands.iter();
        while let Some(arg) = input.next() {
            let bytes = arg.as_bytes();
            if bytes == b"--" {
                trailing.extend(input.map(|a| a.as_bytes()));
                break;
            }
            if let Some(word) = bytes.strip_prefix(b"--") {
                self.long(spec, word, &mut input, true);
                continue;
            }
            if let Some(word) = bytes.strip_prefix(b"-").filter(|v| !v.is_empty()) {
                let try_long = self.config.alternative
                    && (word.len() > 1
                        || !word.first().is_some_and(|b| spec.short.contains_key(b)));
                if !try_long || !self.long(spec, word, &mut input, false) {
                    self.shorts(spec, word, &mut input);
                }
            } else if spec.stop {
                trailing.push(bytes);
                trailing.extend(input.map(|a| a.as_bytes()));
                break;
            } else if spec.ordered {
                quoted(&mut self.bytes, bytes, self.config.shell, self.raw);
            } else {
                trailing.push(bytes);
            }
        }
        self.bytes.extend_from_slice(b" --");
        for operand in trailing {
            quoted(&mut self.bytes, operand, self.config.shell, self.raw);
        }
        self.bytes.push(b'\n');
    }
}

fn main() -> ExitCode {
    Args::run(|| {
        let legacy = env::args_os()
            .nth(1)
            .is_some_and(|s| !s.as_bytes().starts_with(b"-"))
            || env::var_os("GETOPT_COMPATIBLE").is_some();
        let args = Args::parse();
        if args.test {
            return ExitCode::from(4);
        }
        let Some((short, operands)) = args
            .short
            .as_ref()
            .map(|short| (short, args.operands.as_slice()))
            .or_else(|| args.operands.split_first())
        else {
            eprintln!("getopt: missing short option specification");
            return ExitCode::from(2);
        };
        let spec = match Spec::new(short.as_bytes(), &args.long) {
            Ok(spec) => spec,
            Err(e) => {
                eprintln!("getopt: {e}");
                return ExitCode::from(2);
            }
        };
        let mut out = Output {
            config: &args,
            bytes: Vec::new(),
            raw: legacy || args.unquoted,
            failed: false,
        };
        out.parse(&spec, operands);
        if !args.quiet_output
            && let Err(error) = io::stdout().lock().write_all(&out.bytes)
        {
            eprintln!("getopt: {error}");
            return ExitCode::FAILURE;
        }
        if out.failed {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        }
    })
}
