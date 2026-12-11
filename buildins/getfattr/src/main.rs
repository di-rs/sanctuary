use clap::{Parser, ValueEnum};
use cli_fileattrs::Encoding;
use cli_schema::Schema;
use regex::bytes::Regex;
use std::{
    ffi::OsString,
    io::{self, Write},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Clone, Copy, ValueEnum)]
enum Style {
    Text,
    Hex,
    Base64,
}

#[derive(Parser, Schema)]
#[command(version, about, disable_help_flag = true)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each field maps to an independent command-line switch."
)]
struct Args {
    #[arg(long,action=clap::ArgAction::Help)]
    help: Option<bool>,
    #[arg(short = 'd', long, help = "List matching attributes with values")]
    dump: bool,
    #[arg(short = 'n', long, help = "Read a single named attribute")]
    name: Option<OsString>,
    #[arg(
        short = 'm',
        long = "match",
        value_name = "PATTERN",
        help = "List attributes matching a regular expression, or - for all"
    )]
    pattern: Option<String>,
    #[arg(short = 'e', long, value_enum, help = "Value encoding")]
    encoding: Option<Style>,
    #[arg(long, help = "Write raw value bytes without headers")]
    only_values: bool,
    #[arg(long, help = "Preserve leading slashes in file names")]
    absolute_names: bool,
    #[arg(short = 'h', long, help = "Inspect symbolic links themselves")]
    no_dereference: bool,
    #[arg(required = true, help = "Files to inspect")]
    files: Vec<PathBuf>,
}

fn report(
    args: &Args,
    path: &Path,
    matcher: Option<&Regex>,
    output: &mut impl Write,
    warned: &mut bool,
) -> io::Result<()> {
    let mut names = if let Some(n) = &args.name {
        vec![n.clone()]
    } else {
        let list = if args.no_dereference {
            xattr::list(path)
        } else {
            xattr::list_deref(path)
        }?;
        list.filter(|n| {
            matcher.map_or_else(
                || args.pattern.is_some() || n.as_bytes().starts_with(b"user."),
                |regex| regex.is_match(n.as_bytes()),
            )
        })
        .collect()
    };
    names.sort_unstable();
    let mut header = false;
    for name in names {
        let value = if args.dump || args.name.is_some() || args.only_values {
            Some(
                if args.no_dereference {
                    xattr::get(path, &name)
                } else {
                    xattr::get_deref(path, &name)
                }?
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::NotFound,
                        format!("{}: No such attribute", name.to_string_lossy()),
                    )
                })?,
            )
        } else {
            None
        };
        if args.only_values {
            output.write_all(value.as_deref().unwrap_or_default())?;
            continue;
        }
        if !header {
            let raw = path.as_os_str().as_bytes();
            let display = if path.is_absolute() && !args.absolute_names {
                if !*warned {
                    eprintln!("getfattr: Removing leading '/' from absolute path names");
                    *warned = true;
                }
                raw.strip_prefix(b"/").unwrap_or(raw)
            } else {
                raw
            };
            output.write_all(b"# file: ")?;
            output.write_all(display)?;
            output.write_all(b"\n")?;
            header = true;
        }
        output.write_all(name.as_bytes())?;
        if let Some(v) = value
            && !v.is_empty()
        {
            output.write_all(b"=")?;
            let encoding = match args.encoding {
                None => Encoding::Auto,
                Some(Style::Text) => Encoding::Text,
                Some(Style::Hex) => Encoding::Hex,
                Some(Style::Base64) => Encoding::Base64,
            };
            cli_fileattrs::write_value(&mut *output, &v, encoding)?;
        }
        output.write_all(b"\n")?;
    }
    if header {
        output.write_all(b"\n")?;
    }
    Ok(())
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let regex = match args
            .pattern
            .as_deref()
            .filter(|p| *p != "-")
            .map(Regex::new)
            .transpose()
        {
            Ok(pattern) => pattern,
            Err(err) => {
                eprintln!("getfattr: {err}");
                return Ok(ExitCode::FAILURE);
            }
        };
        let mut out = io::stdout().lock();
        let mut warned = false;
        let mut code = ExitCode::SUCCESS;
        for path in &args.files {
            if let Err(err) = report(&args, path, regex.as_ref(), &mut out, &mut warned) {
                eprintln!("{}: {err}", path.display());
                code = ExitCode::FAILURE;
            }
        }
        Ok(code)
    })
}
