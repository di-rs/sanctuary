mod create;
mod create_output;

use clap::{ArgGroup, Parser};
use cli_schema::Schema;
use std::{
    fs::File,
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};
use tar_format::Archive;

#[derive(Parser, Schema)]
#[command(version, about, group(ArgGroup::new("action").required(true).args(["create", "list", "extract"])))]
#[expect(
    clippy::struct_excessive_bools,
    reason = "These fields expose independent tar options"
)]
struct Args {
    #[arg(short, long, help = "Create an archive")]
    create: bool,
    #[arg(short = 't', long, help = "List matching members")]
    list: bool,
    #[arg(
        short = 'x',
        long,
        help = "Extract matching regular files and directories"
    )]
    extract: bool,
    #[arg(
        short = 'z',
        long,
        help = "Compress or decompress the archive with gzip"
    )]
    gzip: bool,
    #[arg(
        short = 'f',
        long,
        value_name = "ARCHIVE",
        default_value = "-",
        help = "Archive path or '-' for a pipe"
    )]
    file: PathBuf,
    #[arg(
        short = 'C',
        long,
        value_name = "DIR",
        default_value = ".",
        help = "Source or extraction directory"
    )]
    directory: PathBuf,
    #[arg(value_name = "MEMBER", help = "Relative paths to archive or select")]
    members: Vec<PathBuf>,
}

fn read_archive<R: Read>(input: R, args: &Args) -> io::Result<()> {
    if args.extract {
        let root = File::open(&args.directory)?;
        // This single-threaded extractor needs owner access while populating new
        // directories. The caller's original mask still governs their final modes.
        let original = rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o077));
        #[cfg_attr(
            target_os = "linux",
            allow(clippy::useless_conversion, reason = "mode_t is narrower on macOS")
        )]
        let mask = u32::from(original.as_raw_mode());
        let explicit_mask = if uzers::get_effective_uid() == 0 {
            0
        } else {
            mask
        };
        let result = cli_archive::extract_to(root, explicit_mask, 0o777 & !mask, |extractor| {
            read_entries(input, args, Some(extractor))
        });
        rustix::process::umask(original);
        result
    } else {
        read_entries(input, args, None)
    }
}

fn read_entries<R: Read>(
    input: R,
    args: &Args,
    mut extraction: Option<&mut cli_archive::Extractor>,
) -> io::Result<()> {
    let mut input = BufReader::new(input);
    if input.fill_buf()?.is_empty() {
        return Err(io::Error::other("empty archive"));
    }
    let mut archive = Archive::new(input);
    let mut matched = vec![false; args.members.len()];
    let mut output = io::stdout().lock();
    for item in archive.entries()? {
        let mut entry = item?;
        let path = entry.path()?.into_owned();
        let mut selected = args.members.is_empty();
        for (requested, found) in args.members.iter().zip(&mut matched) {
            if path.starts_with(requested) {
                *found = true;
                selected = true;
            }
        }
        if selected {
            if let Some(extractor) = extraction.as_deref_mut() {
                let kind = entry.header().entry_type();
                let member = if kind.is_dir() {
                    let mode = entry.header().mode()?;
                    if path == Path::new(".") {
                        extractor.defer_root_mode(mode)?;
                    }
                    cli_archive::Member::Directory(mode)
                } else if kind.is_file() {
                    cli_archive::Member::File(entry.header().mode()?)
                } else {
                    return Err(io::Error::other(format!(
                        "{}: unsupported member type",
                        path.display()
                    )));
                };
                let expected = entry.size();
                extractor.extract(&path, member, true, |output| {
                    if io::copy(&mut entry, output)? == expected {
                        Ok(())
                    } else {
                        Err(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "truncated archive member",
                        ))
                    }
                })?;
            } else {
                output.write_all(path.as_os_str().as_encoded_bytes())?;
                output.write_all(b"\n")?;
            }
        }
    }
    io::copy(&mut archive.into_inner(), &mut io::sink())?;
    if let Some((missing, _)) = args.members.iter().zip(matched).find(|(_, found)| !found) {
        return Err(io::Error::other(format!(
            "{}: member not found",
            missing.display()
        )));
    }
    output.flush()
}

fn run(args: &Args) -> io::Result<()> {
    if args.create {
        return create::archive(args);
    }
    let input: Box<dyn Read> = if args.file == Path::new("-") {
        Box::new(io::stdin().lock())
    } else {
        Box::new(File::open(&args.file)?)
    };
    if args.gzip {
        read_archive(flate2::read::MultiGzDecoder::new(input), args)
    } else {
        read_archive(input, args)
    }
}

fn main() -> ExitCode {
    Args::run(|| match run(&Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("tar: {error}");
            ExitCode::from(2)
        }
    })
}
