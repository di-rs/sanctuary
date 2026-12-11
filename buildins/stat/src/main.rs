use chrono::{DateTime, Local, TimeZone};
use clap::Parser;
use cli_mode::display::{permissions, type_info};
use cli_schema::Schema;
use std::{
    fs::{self, Metadata},
    io::{self, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short = 'L', long, help = "Follow symbolic links")]
    dereference: bool,
    #[arg(
        short = 'c',
        long,
        conflicts_with = "terse",
        help = "Print selected percent-format fields and a trailing newline"
    )]
    format: Option<String>,
    #[arg(short = 't', long, help = "Print one terse record per file")]
    terse: bool,
    #[arg(
        required = true,
        value_name = "FILE",
        help = "Files whose metadata to print"
    )]
    files: Vec<PathBuf>,
}

fn time(meta: &Metadata, kind: char) -> Option<DateTime<Local>> {
    let (sec, ns) = match kind {
        'w' | 'W' => return meta.created().ok().map(DateTime::from),
        'x' | 'X' => (meta.atime(), meta.atime_nsec()),
        'y' | 'Y' => (meta.mtime(), meta.mtime_nsec()),
        _ => (meta.ctime(), meta.ctime_nsec()),
    };
    Local.timestamp_opt(sec, u32::try_from(ns).ok()?).single()
}

fn timestamp(meta: &Metadata, kind: char) -> String {
    let value = time(meta, kind);
    if kind.is_uppercase() {
        value.map_or(0, |date| date.timestamp()).to_string()
    } else {
        value.map_or_else(
            || "-".into(),
            |date| date.format("%Y-%m-%d %H:%M:%S%.9f %z").to_string(),
        )
    }
}

fn owner(meta: &Metadata) -> String {
    uzers::get_user_by_uid(meta.uid()).map_or_else(
        || "UNKNOWN".into(),
        |user| user.name().to_string_lossy().into_owned(),
    )
}
fn group(meta: &Metadata) -> String {
    uzers::get_group_by_gid(meta.gid()).map_or_else(
        || "UNKNOWN".into(),
        |group| group.name().to_string_lossy().into_owned(),
    )
}

fn formatted(output: &mut impl Write, fmt: &str, path: &Path, meta: &Metadata) -> io::Result<()> {
    let mut fields = fmt.chars();
    while let Some(c) = fields.next() {
        if c != '%' {
            write!(output, "{c}")?;
            continue;
        }
        match fields.next() {
            Some('n') => output.write_all(path.as_os_str().as_encoded_bytes())?,
            Some('a') => write!(output, "{:o}", meta.mode() & 0o7777)?,
            Some('A') => output.write_all(permissions(meta).as_bytes())?,
            Some('b') => write!(output, "{}", meta.blocks())?,
            Some('B') => output.write_all(b"512")?,
            Some('d') => write!(output, "{}", meta.dev())?,
            Some('D') => write!(output, "{:x}", meta.dev())?,
            Some('f') => write!(output, "{:x}", meta.mode())?,
            Some('F') => output.write_all(type_info(meta).1.as_bytes())?,
            Some('g') => write!(output, "{}", meta.gid())?,
            Some('G') => output.write_all(group(meta).as_bytes())?,
            Some('h') => write!(output, "{}", meta.nlink())?,
            Some('i') => write!(output, "{}", meta.ino())?,
            Some('o') => write!(output, "{}", meta.blksize())?,
            Some('s') => write!(output, "{}", meta.len())?,
            Some('u') => write!(output, "{}", meta.uid())?,
            Some('U') => output.write_all(owner(meta).as_bytes())?,
            Some('t') => write!(output, "{:x}", cli_mounts::device_numbers(meta.rdev()).0)?,
            Some('T') => write!(output, "{:x}", cli_mounts::device_numbers(meta.rdev()).1)?,
            Some(k @ ('x' | 'X' | 'y' | 'Y' | 'z' | 'Z' | 'w' | 'W')) => {
                output.write_all(timestamp(meta, k).as_bytes())?;
            }
            Some('%') | None => output.write_all(b"%")?,
            Some(_) => output.write_all(b"?")?,
        }
    }
    output.write_all(b"\n")
}

fn describe(output: &mut impl Write, path: &Path, meta: &Metadata) -> io::Result<()> {
    write!(output, "  File: ")?;
    output.write_all(path.as_os_str().as_encoded_bytes())?;
    if meta.is_symlink() {
        write!(output, " -> ")?;
        output.write_all(fs::read_link(path)?.as_os_str().as_encoded_bytes())?;
    }
    writeln!(
        output,
        "\n  Size: {:<10}\tBlocks: {:<10} IO Block: {:<6} {}",
        meta.len(),
        meta.blocks(),
        meta.blksize(),
        type_info(meta).1
    )?;
    let (major, minor) = cli_mounts::device_numbers(meta.dev());
    writeln!(
        output,
        "Device: {major},{minor}\tInode: {:<11} Links: {}",
        meta.ino(),
        meta.nlink()
    )?;
    writeln!(
        output,
        "Access: ({:04o}/{})  Uid: ({:5}/{:>8})   Gid: ({:5}/{:>8})",
        meta.mode() & 0o7777,
        permissions(meta),
        meta.uid(),
        owner(meta),
        meta.gid(),
        group(meta)
    )?;
    for (label, key) in [
        ("Access", 'x'),
        ("Modify", 'y'),
        ("Change", 'z'),
        (" Birth", 'w'),
    ] {
        writeln!(output, "{label}: {}", timestamp(meta, key))?;
    }
    Ok(())
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let mut output = io::BufWriter::new(io::stdout().lock());
        let mut status = ExitCode::SUCCESS;
        for path in args.files {
            let metadata = if args.dereference {
                fs::metadata(&path)
            } else {
                fs::symlink_metadata(&path)
            };
            match metadata {
                Ok(meta) => {
                    if let Some(ref fmt) = args.format {
                        formatted(&mut output, fmt, &path, &meta)?;
                    } else if args.terse {
                        formatted(
                            &mut output,
                            "%n %s %b %f %u %g %D %i %h %t %T %X %Y %Z %W %o",
                            &path,
                            &meta,
                        )?;
                    } else {
                        describe(&mut output, &path, &meta)?;
                    }
                }
                Err(error) => {
                    eprintln!("stat: {}: {error}", path.display());
                    status = ExitCode::FAILURE;
                }
            }
        }
        output.flush()?;
        Ok(status)
    })
}
