use clap::Args;
use std::{
    ffi::{OsStr, OsString},
    fs::{self, File, FileTimes},
    io::{self, BufReader, BufWriter, IsTerminal, Read, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, PermissionsExt, fchown},
    },
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each field corresponds to a separate compression switch"
)]
pub struct Options {
    #[arg(short, long, help = "Decompress input")]
    decompress: bool,
    #[arg(
        short = 'c',
        long,
        alias = "to-stdout",
        conflicts_with = "test",
        help = "Write to stdout and keep input files"
    )]
    stdout: bool,
    #[arg(
        short,
        long,
        conflicts_with = "rm",
        help = "Keep input files after successful conversion"
    )]
    keep: bool,
    #[arg(
        long,
        help = "Remove converted input files after publishing their output"
    )]
    rm: bool,
    #[arg(short, long, help = "Replace existing destination files")]
    force: bool,
    #[arg(
        short,
        long,
        help = "Verify compressed input and discard the decoded data"
    )]
    test: bool,
    #[arg(value_name = "FILE", help = "Input files, with '-' for stdin")]
    files: Vec<PathBuf>,
}

pub type Transform = fn(&mut dyn Read, &mut dyn Write, bool) -> io::Result<()>;

fn destination(input: &Path, suffix: &str, decompress: bool) -> io::Result<PathBuf> {
    let name = input
        .file_name()
        .ok_or_else(|| io::Error::other("missing file name"))?;
    if decompress {
        let stem = name
            .as_bytes()
            .strip_suffix(suffix.as_bytes())
            .filter(|bytes| !bytes.is_empty())
            .ok_or_else(|| io::Error::other(format!("expected {suffix} suffix")))?;
        Ok(input.with_file_name(OsStr::from_bytes(stem)))
    } else if name.as_bytes().ends_with(suffix.as_bytes()) {
        Err(io::Error::other(format!("already has {suffix} suffix")))
    } else {
        let mut new_name = OsString::from(name);
        new_name.push(suffix);
        Ok(input.with_file_name(new_name))
    }
}

fn stream(input: &mut dyn Read, options: &Options, transform: Transform) -> io::Result<()> {
    if options.test {
        return transform(input, &mut io::sink(), true);
    }
    let mut output = io::stdout().lock();
    if !options.decompress && !options.force && output.is_terminal() {
        return Err(io::Error::other(
            "refusing to write compressed bytes to a terminal",
        ));
    }
    let mut buffered = BufWriter::new(&mut output);
    transform(input, &mut buffered, options.decompress)?;
    buffered.flush()
}

const fn gzip_mode_warning(mode: u32, force: bool) -> Option<&'static str> {
    if mode & 0o4000 != 0 {
        Some("is set-user-ID on execution - ignored")
    } else if mode & 0o2000 != 0 {
        Some("is set-group-ID on execution - ignored")
    } else if mode & 0o1000 != 0 && !force {
        Some("has the sticky bit set - file ignored")
    } else {
        None
    }
}

#[cfg(target_os = "linux")]
fn copy_access_acl(input: &File, output: &File) -> io::Result<()> {
    use xattr::FileExt;
    const ACCESS: &str = "system.posix_acl_access";
    let read = |file: &File| match file.get_xattr(ACCESS) {
        Err(err) if err.kind() == io::ErrorKind::Unsupported => Ok(None),
        result => result,
    };
    if let Some(acl) = read(input)? {
        output.set_xattr(ACCESS, &acl)?;
    } else if read(output)?.is_some() {
        output.remove_xattr(ACCESS)?;
    }
    Ok(())
}

fn preserve_metadata(output: &File, input: &File) -> io::Result<()> {
    let source = input.metadata()?;
    for (owner, group) in [(Some(source.uid()), None), (None, Some(source.gid()))] {
        if let Err(error) = fchown(output, owner, group)
            && error.kind() != io::ErrorKind::PermissionDenied
        {
            return Err(error);
        }
    }
    #[cfg(target_os = "linux")]
    copy_access_acl(input, output)?;
    output.set_permissions(fs::Permissions::from_mode(source.mode() & 0o777))?;
    output.set_times(FileTimes::new().set_modified(source.modified()?))
}

fn convert_file(
    path: &Path,
    suffix: &str,
    keep_by_default: bool,
    options: &Options,
    transform: Transform,
) -> io::Result<Option<&'static str>> {
    if options.stdout || options.test {
        return stream(&mut BufReader::new(File::open(path)?), options, transform).map(|()| None);
    }
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(io::Error::other("expected a regular file"));
    }
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    if suffix == ".gz"
        && let Some(message) = gzip_mode_warning(metadata.mode(), options.force)
    {
        return Ok(Some(message));
    }
    let remove_source = options.rm || (!keep_by_default && !options.keep);
    if !keep_by_default && remove_source && !options.force && metadata.nlink() > 1 {
        return Err(io::Error::other(
            "input has multiple hard links; use --force to replace it",
        ));
    }
    let dest = destination(path, suffix, options.decompress)?;
    if !options.force && fs::symlink_metadata(&dest).is_ok() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} already exists", dest.display()),
        ));
    }
    let mut output = tempfile::NamedTempFile::new_in(
        dest.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new(".")),
    )?;
    let mut writer = BufWriter::new(output.as_file_mut());
    transform(&mut BufReader::new(&file), &mut writer, options.decompress)?;
    writer.flush()?;
    drop(writer);
    preserve_metadata(output.as_file(), &file)?;
    if options.force {
        output.persist(&dest)?;
    } else {
        output.persist_noclobber(&dest)?;
    }
    if remove_source {
        let current = fs::symlink_metadata(path)?;
        if (current.dev(), current.ino()) != (metadata.dev(), metadata.ino()) {
            return Err(io::Error::other("input changed during conversion"));
        }
        fs::remove_file(path)?;
    }
    Ok(None)
}

pub fn run(
    program: &str,
    suffix: &str,
    keep_by_default: bool,
    options: &Options,
    transform: Transform,
) -> ExitCode {
    let mut status = ExitCode::SUCCESS;
    let files = options.files.iter().map(PathBuf::as_path);
    for path in files.chain(options.files.is_empty().then_some(Path::new("-"))) {
        let result = if path == Path::new("-") {
            stream(&mut io::stdin().lock(), options, transform).map(|()| None)
        } else {
            convert_file(path, suffix, keep_by_default, options, transform)
        };
        match result {
            Ok(None) => {}
            Ok(Some(warning)) => {
                eprintln!("{program}: {} {warning}", path.display());
                if status == ExitCode::SUCCESS {
                    status = ExitCode::from(2);
                }
            }
            Err(error) => {
                eprintln!("{program}: {}: {error}", path.display());
                status = ExitCode::FAILURE;
            }
        }
    }
    status
}
