use clap::{Parser, ValueEnum};
use cli_mounts as mounts;
use cli_schema::Schema;
use mounts::Mount;
use nix::sys::statvfs::statvfs;
use std::{
    collections::HashSet,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Field {
    Source,
    Fstype,
    Size,
    Used,
    Avail,
    Pcent,
    Itotal,
    Iused,
    Iavail,
    Ipcent,
    Target,
}
impl Field {
    const fn label(self, args: &Args) -> &'static str {
        match self {
            Self::Source => "Filesystem",
            Self::Fstype => "Type",
            Self::Size if args.human => "Size",
            Self::Size if args.posix => "1024-blocks",
            Self::Size => "1K-blocks",
            Self::Used => "Used",
            Self::Avail if args.posix => "Available",
            Self::Avail => "Avail",
            Self::Pcent if args.posix => "Capacity",
            Self::Pcent => "Use%",
            Self::Itotal => "Inodes",
            Self::Iused => "IUsed",
            Self::Iavail => "IFree",
            Self::Ipcent => "IUse%",
            Self::Target => "Mounted on",
        }
    }
    const fn left(self) -> bool {
        matches!(self, Self::Source | Self::Fstype | Self::Target)
    }
}

#[derive(Parser, Schema)]
#[command(version, about, disable_help_flag = true)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "The display and filesystem-selection flags are independent public options"
)]
struct Args {
    #[arg(long,action=clap::ArgAction::Help,help="Print help")]
    help: Option<bool>,
    #[arg(
        short = 'h',
        long = "human-readable",
        help = "Display sizes in powers of 1024"
    )]
    human: bool,
    #[arg(
        short = 'k',
        conflicts_with = "human",
        help = "Display counts in 1024-byte blocks (the default)"
    )]
    kib: bool,
    #[arg(
        short = 'i',
        long,
        conflicts_with = "output",
        help = "Display inode counts"
    )]
    inodes: bool,
    #[arg(
        short = 'P',
        long = "portability",
        conflicts_with = "output",
        help = "Use POSIX headings and one line per filesystem"
    )]
    posix: bool,
    #[arg(
        short = 'T',
        long,
        conflicts_with = "output",
        help = "Include the filesystem type"
    )]
    print_type: bool,
    #[arg(short, long, help = "Include listed mounts reporting zero blocks")]
    all: bool,
    #[arg(
        long,
        value_enum,
        value_delimiter = ',',
        help = "Comma-separated output fields"
    )]
    output: Vec<Field>,
    #[arg(
        value_name = "FILE",
        help = "Report the filesystem containing each operand"
    )]
    files: Vec<PathBuf>,
}

fn percent(used: u128, available: u128) -> String {
    let denominator = used.saturating_add(available);
    if denominator == 0 {
        "-".into()
    } else {
        format!("{}%", used.saturating_mul(100).div_ceil(denominator))
    }
}
fn count(bytes: u128, human: bool) -> String {
    if !human {
        return bytes.div_ceil(1024).to_string();
    }
    if bytes < 1024 {
        return bytes.to_string();
    }
    let mut unit = 1_u128;
    for suffix in ['K', 'M', 'G', 'T', 'P', 'E', 'Z', 'Y'] {
        unit = unit.saturating_mul(1024);
        let tenths = bytes.saturating_mul(10).div_ceil(unit);
        if tenths <= 10_230 {
            return if tenths < 100 {
                format!("{}.{}{suffix}", tenths / 10, tenths % 10)
            } else {
                format!("{}{suffix}", tenths.div_ceil(10))
            };
        }
    }
    bytes.to_string()
}

fn record(
    mount: &Mount,
    path: &Path,
    args: &Args,
    fields: &[Field],
) -> io::Result<Option<Vec<String>>> {
    let stat = statvfs(path)?;
    let blocks = u128::from(stat.blocks());
    if args.files.is_empty() && !args.all && blocks == 0 {
        return Ok(None);
    }
    let unit = u128::from(stat.fragment_size());
    let available = u128::from(stat.blocks_available());
    let used = blocks.saturating_sub(u128::from(stat.blocks_free()));
    let itotal = u128::from(stat.files());
    let ifree = u128::from(stat.files_free());
    let iused = itotal.saturating_sub(ifree);
    Ok(Some(
        fields
            .iter()
            .map(|field| match field {
                Field::Source => mount.source.clone(),
                Field::Fstype => mount.kind.clone(),
                Field::Target => mount.target.to_string_lossy().into_owned(),
                Field::Size => count(blocks.saturating_mul(unit), args.human),
                Field::Used => count(used.saturating_mul(unit), args.human),
                Field::Avail => count(available.saturating_mul(unit), args.human),
                Field::Pcent => percent(used, available),
                Field::Itotal => itotal.to_string(),
                Field::Iused => iused.to_string(),
                Field::Iavail => ifree.to_string(),
                Field::Ipcent => percent(iused, ifree),
            })
            .collect(),
    ))
}

fn show(fields: &[Field], rows: &[Vec<String>], args: &Args) -> io::Result<()> {
    let header = fields
        .iter()
        .map(|f| f.label(args).to_string())
        .collect::<Vec<_>>();
    let mut widths: Vec<_> = header.iter().map(String::len).collect();
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.len());
        }
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    for row in std::iter::once(&header).chain(rows) {
        for (index, ((cell, width), field)) in row.iter().zip(&widths).zip(fields).enumerate() {
            if index > 0 {
                out.write_all(b" ")?;
            }
            if field.left() && index.saturating_add(1) == fields.len() {
                out.write_all(cell.as_bytes())?;
            } else if field.left() {
                write!(out, "{cell:<width$}")?;
            } else {
                write!(out, "{cell:>width$}")?;
            }
        }
        out.write_all(b"\n")?;
    }
    out.flush()
}

fn run(args: &Args) -> io::Result<ExitCode> {
    let mut fields = args.output.clone();
    if fields.is_empty() {
        fields.push(Field::Source);
        if args.print_type {
            fields.push(Field::Fstype);
        }
        if args.inodes {
            fields.extend([Field::Itotal, Field::Iused, Field::Iavail, Field::Ipcent]);
        } else {
            fields.extend([Field::Size, Field::Used, Field::Avail, Field::Pcent]);
        }
        fields.push(Field::Target);
    }
    let mounts = if args.files.is_empty() || cfg!(target_os = "linux") {
        mounts::list()?
    } else {
        Vec::new()
    };
    let mut rows = Vec::new();
    let mut status = ExitCode::SUCCESS;
    if args.files.is_empty() {
        let mut seen = HashSet::new();
        for mount in &mounts {
            if !args.all && !seen.insert((&mount.source, &mount.target)) {
                continue;
            }
            if let Some(row) = record(mount, &mount.target, args, &fields)? {
                rows.push(row);
            }
        }
    } else {
        for file in &args.files {
            match mounts::containing(file, &mounts)
                .and_then(|mount| record(&mount, file, args, &fields))
            {
                Ok(Some(row)) => rows.push(row),
                Ok(None) => {}
                Err(error) => {
                    eprintln!("df: {}: {error}", file.display());
                    status = ExitCode::FAILURE;
                }
            }
        }
    }
    if !rows.is_empty() {
        show(&fields, &rows, args)?;
    }
    Ok(status)
}
fn main() -> io::Result<ExitCode> {
    Args::run(|| run(&Args::parse()))
}
