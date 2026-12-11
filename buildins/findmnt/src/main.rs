use clap::{Parser, ValueEnum};
use cli_mounts::Mount;
use cli_schema::Schema;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Clone, Copy, ValueEnum)]
enum Field {
    Target,
    Source,
    Fstype,
    Options,
    Fsroot,
}
impl Field {
    const fn label(self) -> &'static str {
        match self {
            Self::Target => "TARGET",
            Self::Source => "SOURCE",
            Self::Fstype => "FSTYPE",
            Self::Options => "OPTIONS",
            Self::Fsroot => "FSROOT",
        }
    }
    fn value(self, m: &Mount) -> String {
        match self {
            Self::Target => m.target.to_string_lossy().into_owned(),
            Self::Source if m.root != Path::new("/") => {
                format!("{}[{}]", m.source, m.root.display())
            }
            Self::Source => m.source.clone(),
            Self::Fstype => m.kind.clone(),
            Self::Options => m.options.clone(),
            Self::Fsroot => m.root.to_string_lossy().into_owned(),
        }
    }
}
#[derive(Parser, Schema)]
#[command(version, about)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Listing selection and output format switches are independently addressable"
)]
struct Args {
    #[arg(
        short = 'T',
        long,
        conflicts_with = "mountpoint",
        help = "Find the filesystem containing a path"
    )]
    target: Option<PathBuf>,
    #[arg(short = 'M', long, help = "Match this mount point exactly")]
    mountpoint: Option<PathBuf>,
    #[arg(short = 'S', long, help = "Filter by mount source")]
    source: Option<String>,
    #[arg(
        short = 't',
        long,
        value_delimiter = ',',
        help = "Filter by filesystem type"
    )]
    types: Vec<String>,
    #[arg(
        short = 'F',
        long,
        help = "Read a Linux mountinfo file in place of the live mount table"
    )]
    tab_file: Option<PathBuf>,
    #[arg(
        short = 'o',
        long,
        value_enum,
        ignore_case = true,
        value_delimiter = ',',
        default_value = "target,source,fstype,options",
        help = "Comma-separated output fields"
    )]
    output: Vec<Field>,
    #[arg(short = 'n', long, help = "Omit the table headings")]
    noheadings: bool,
    #[arg(short = 'l', long, help = "List results in a flat table (the default)")]
    list: bool,
    #[arg(
        short = 'r',
        long,
        conflicts_with = "json",
        help = "Print raw columns without padding"
    )]
    raw: bool,
    #[arg(short = 'J', long, help = "Write a JSON filesystem list")]
    json: bool,
    #[arg(short = 'f', long, help = "Stop after the first match")]
    first_only: bool,
}

fn rows(args: &Args) -> io::Result<Vec<Mount>> {
    let mut mounts = if let Some(path) = &args.tab_file {
        cli_mounts::read_mountinfo(io::BufReader::new(fs::File::open(path)?))?
    } else {
        cli_mounts::list()?
    };
    if let Some(path) = &args.target {
        let matching = if args.tab_file.is_some() {
            let absolute = std::path::absolute(path)?;
            mounts
                .iter()
                .filter(|mount| absolute.starts_with(&mount.target))
                .max_by_key(|mount| mount.target.as_os_str().len())
                .cloned()
        } else {
            Some(cli_mounts::containing(path, &mounts)?)
        };
        mounts = matching.into_iter().collect();
    }
    if args.tab_file.is_none()
        && cfg!(target_os = "macos")
        && let Some(path) = &args.mountpoint
        && path.exists()
    {
        let mount = cli_mounts::containing(path, &mounts)?;
        if !mounts.iter().any(|m| m.target == mount.target) {
            mounts.push(mount);
        }
    }
    mounts.retain(|m| {
        args.mountpoint.as_ref().is_none_or(|p| p == &m.target)
            && args.source.as_ref().is_none_or(|s| s == &m.source)
            && match args.types.split_first() {
                None => true,
                Some((first, rest)) => first.strip_prefix("no").map_or_else(
                    || args.types.contains(&m.kind),
                    |excluded| excluded != m.kind && !rest.contains(&m.kind),
                ),
            }
    });
    if args.first_only {
        mounts.truncate(1);
    }
    Ok(mounts)
}
fn escaped(text: &str) -> String {
    let mut encoded = String::new();
    for c in text.chars() {
        match c {
            ' ' => encoded.push_str("\\x20"),
            '\t' => encoded.push_str("\\x09"),
            '\n' => encoded.push_str("\\x0a"),
            '\\' => encoded.push_str("\\x5c"),
            _ => encoded.push(c),
        }
    }
    encoded
}

fn output(args: &Args, mounts: &[Mount], out: &mut impl Write) -> io::Result<()> {
    if args.json {
        let records = mounts
            .iter()
            .map(|m| {
                args.output
                    .iter()
                    .map(|f| {
                        (
                            f.label().to_lowercase(),
                            serde_json::Value::String(f.value(m)),
                        )
                    })
                    .collect::<serde_json::Map<_, _>>()
            })
            .collect::<Vec<_>>();
        serde_json::to_writer_pretty(&mut *out, &serde_json::json!({"filesystems":records}))?;
        return out.write_all(b"\n");
    }
    let names = args
        .output
        .iter()
        .map(|f| f.label().to_owned())
        .collect::<Vec<_>>();
    let mut data = Vec::new();
    if !args.noheadings {
        data.push(names);
    }
    data.extend(
        mounts
            .iter()
            .map(|m| args.output.iter().map(|field| field.value(m)).collect()),
    );
    let mut widths = vec![0; args.output.len()];
    for row in &data {
        for (w, s) in widths.iter_mut().zip(row) {
            *w = (*w).max(s.len());
        }
    }
    for row in data {
        for (index, (cell, width)) in row.into_iter().zip(&widths).enumerate() {
            if index > 0 {
                out.write_all(b" ")?;
            }
            if args.raw {
                out.write_all(escaped(&cell).as_bytes())?;
            } else if index.saturating_add(1) == widths.len() {
                out.write_all(cell.as_bytes())?;
            } else {
                write!(out, "{cell:<width$}")?;
            }
        }
        out.write_all(b"\n")?;
    }
    Ok(())
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let mounts = match rows(&args) {
            Ok(m) => m,
            Err(e) => {
                eprintln!("findmnt: {e}");
                return Ok(ExitCode::FAILURE);
            }
        };
        let mut out = io::BufWriter::new(io::stdout().lock());
        if mounts.is_empty() {
            let lookup = args.target.is_some()
                || args.mountpoint.is_some()
                || args.source.is_some()
                || args.list
                || args.first_only
                || args.raw;
            if lookup {
                return Ok(ExitCode::FAILURE);
            }
            if args.json {
                out.write_all(b"{\n   \"filesystems\": [\n\n   ]\n}\n")?;
                out.flush()?;
            }
            return Ok(ExitCode::SUCCESS);
        }
        output(&args, &mounts, &mut out)?;
        out.flush()?;
        Ok(ExitCode::SUCCESS)
    })
}
