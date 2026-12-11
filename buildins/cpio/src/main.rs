mod newc;

use clap::{ArgGroup, Parser};
use cli_schema::Schema;
use std::{
    ffi::OsString,
    fs::{self, File},
    io::{self, BufRead, BufReader, BufWriter, Read, Write},
    os::unix::{ffi::OsStringExt, fs::MetadataExt},
    path::{Component, Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about, group(ArgGroup::new("action").required(true).multiple(true).args(["create", "extract", "list"])))]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each switch exposes a distinct cpio behavior"
)]
struct Args {
    #[arg(short = 'o', long, conflicts_with_all = ["list", "extract"], help = "Read file names from stdin and create a newc archive")]
    create: bool,
    #[arg(short = 'i', long, help = "Extract regular files and directories")]
    extract: bool,
    #[arg(short = 't', long, help = "List member names")]
    list: bool,
    #[arg(short = 'H', long, value_name = "FORMAT", value_parser = ["newc"], help = "Write the newc format")]
    format: Option<String>,
    #[arg(
        short = 'F',
        long,
        value_name = "ARCHIVE",
        help = "Read or write this archive file"
    )]
    file: Option<PathBuf>,
    #[arg(
        short = '0',
        long,
        requires = "create",
        help = "Read NUL-separated input names"
    )]
    null: bool,
    #[arg(
        short = 'd',
        long,
        requires = "extract",
        help = "Create missing parent directories"
    )]
    make_directories: bool,
    #[arg(long, help = "Suppress the summary of 512-byte blocks")]
    quiet: bool,
}

fn create(out: impl Write, args: &Args, excluded: &[(u64, u64)]) -> io::Result<u64> {
    let mut output = BufWriter::new(out);
    let mut total = 0_u64;
    let mut inode = 1_u32;
    for name in io::stdin().lock().split(if args.null { 0 } else { b'\n' }) {
        let path = PathBuf::from(OsString::from_vec(name?));
        if path.as_os_str().is_empty() {
            continue;
        }
        if path
            .components()
            .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
            || path == Path::new("TRAILER!!!")
        {
            return Err(io::Error::other(format!(
                "{}: invalid member name",
                path.display()
            )));
        }
        let meta = fs::symlink_metadata(&path)?;
        if excluded.contains(&(meta.dev(), meta.ino())) {
            continue;
        }
        let (size, reader): (u32, Box<dyn Read>) = if meta.is_dir() {
            (0, Box::new(io::empty()))
        } else if meta.is_file() {
            let file = File::open(&path)?;
            let observed = file.metadata()?;
            if (meta.dev(), meta.ino()) != (observed.dev(), observed.ino()) {
                return Err(io::Error::other("input changed during archive creation"));
            }
            (
                u32::try_from(observed.len()).map_err(io::Error::other)?,
                Box::new(file),
            )
        } else {
            return Err(io::Error::other(format!(
                "{}: unsupported input type",
                path.display()
            )));
        };
        let header = newc::Header {
            inode,
            mode: meta.mode(),
            uid: meta.uid(),
            gid: meta.gid(),
            mtime: u32::try_from(meta.mtime()).unwrap_or_default(),
            size,
        };
        total = total.saturating_add(header.write(&mut output, &path, reader)?);
        inode = inode
            .checked_add(1)
            .ok_or_else(|| io::Error::other("too many archive entries"))?;
    }
    total = total.saturating_add(newc::Header::default().write(
        &mut output,
        Path::new("TRAILER!!!"),
        io::empty(),
    )?);
    newc::zeroes(&mut output, total.wrapping_neg() & 511)?;
    output.flush()?;
    Ok(total.div_ceil(512))
}

fn read(input: impl Read, args: &Args) -> io::Result<u64> {
    if args.list {
        read_entries(input, args, None)
    } else {
        let root = File::open(".")?;
        // GNU cpio restores explicit directory permissions even under an owner-restrictive umask.
        // This single-threaded extraction creates file data and staging directories owner-only.
        let mask = rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o077));
        #[cfg_attr(
            target_os = "linux",
            allow(clippy::useless_conversion, reason = "mode_t is narrower on macOS")
        )]
        let implicit_mode = u32::from(0o777 & !mask.as_raw_mode());
        let result = cli_archive::extract_to(root, 0, implicit_mode, |extractor| {
            read_entries(input, args, Some(extractor))
        });
        rustix::process::umask(mask);
        result
    }
}

fn read_entries(
    input: impl Read,
    args: &Args,
    mut extraction: Option<&mut cli_archive::Extractor>,
) -> io::Result<u64> {
    let mut input = BufReader::new(input);
    let mut output = io::BufWriter::new(io::stdout().lock());
    let mut total = 0_u64;
    loop {
        let entry = newc::Record::read(&mut input)?;
        total = total.saturating_add(entry.encoded_size);
        if entry.path == Path::new("TRAILER!!!") {
            if entry.size != 0 {
                return Err(io::Error::other("invalid trailer length"));
            }
            output.flush()?;
            return Ok(total.div_ceil(512));
        }
        if let Some(extractor) = extraction.as_deref_mut() {
            let kind = match entry.mode & 0o170_000 {
                0o040_000 if entry.size == 0 => cli_archive::Member::Directory(entry.mode),
                0o100_000 if entry.links == 1 => cli_archive::Member::File(entry.mode),
                _ => {
                    return Err(io::Error::other(format!(
                        "{}: unsupported member type",
                        entry.path.display()
                    )));
                }
            };
            extractor.extract(&entry.path, kind, args.make_directories, |out| {
                newc::copy_data(&mut input, out, entry.size, entry.checksum)
            })?;
        } else {
            newc::copy_data(&mut input, &mut io::sink(), entry.size, entry.checksum)?;
            output.write_all(entry.path.as_os_str().as_encoded_bytes())?;
            output.write_all(b"\n")?;
        }
        newc::skip(&mut input, u64::from(entry.size).wrapping_neg() & 3)?;
    }
}

fn process(args: &Args) -> io::Result<()> {
    let blocks = if args.create {
        if let Some(path) = &args.file {
            let parent = path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            let destination =
                cli_archive::Destination::inspect(path, cli_archive::ArchiveOperation::Create)?;
            let mut output = tempfile::NamedTempFile::new_in(parent)?;
            let meta = output.as_file().metadata()?;
            let mut omit = vec![(meta.dev(), meta.ino())];
            if let Ok(previous) = fs::metadata(path) {
                omit.push((previous.dev(), previous.ino()));
            }
            let blocks = create(output.as_file_mut(), args, &omit)?;
            destination.publish(output, parent, path)?;
            blocks
        } else {
            let output = cli_archive::redirected_stdout_identity()?;
            create(io::stdout().lock(), args, output.as_slice())?
        }
    } else if let Some(path) = &args.file {
        read(File::open(path)?, args)?
    } else {
        read(io::stdin().lock(), args)?
    };
    if !args.quiet {
        eprintln!("{blocks} block{}", if blocks == 1 { "" } else { "s" });
    }
    Ok(())
}

fn main() -> ExitCode {
    Args::run(|| match process(&Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("cpio: {error}");
            ExitCode::from(2)
        }
    })
}
