use crate::Args;
use std::{
    fs::{self, File, Metadata},
    io::{self, BufWriter, Read, Write},
    os::unix::fs::MetadataExt,
    path::{Component, Path},
};
use tar_format::{Builder, EntryType, Header};

fn identity(meta: &Metadata) -> (u64, u64) {
    (meta.dev(), meta.ino())
}

fn append<W: Write>(
    tar: &mut Builder<W>,
    directory: &Path,
    member: &Path,
    exclude: &[(u64, u64)],
) -> io::Result<()> {
    let path = directory.join(member);
    let meta = fs::symlink_metadata(&path)?;
    if exclude.contains(&identity(&meta)) {
        return Ok(());
    }
    let mut header = Header::new_gnu();
    header.set_metadata(&meta);
    if meta.is_dir() {
        header.set_entry_type(EntryType::Directory);
        header.set_size(0);
        tar.append_data(&mut header, member, io::empty())?;
        let mut children: Vec<_> = fs::read_dir(path)?
            .map(|entry| entry.map(|item| item.file_name()))
            .collect::<io::Result<_>>()?;
        children.sort_unstable();
        for child in children {
            append(tar, directory, &member.join(child), exclude)?;
        }
    } else if meta.is_file() {
        let input = File::open(&path)?;
        let current = input.metadata()?;
        if identity(&current) != identity(&meta) {
            return Err(io::Error::other(format!(
                "{} changed during archive creation",
                path.display()
            )));
        }
        header.set_metadata(&current);
        let mut reader = input.take(current.len());
        tar.append_data(&mut header, member, &mut reader)?;
        if reader.limit() != 0 {
            return Err(io::Error::other(format!(
                "{} was truncated during archive creation",
                path.display()
            )));
        }
    } else {
        return Err(io::Error::other(format!(
            "{}: unsupported file type",
            path.display()
        )));
    }
    Ok(())
}

fn write<W: Write>(out: W, args: &Args, exclude: &[(u64, u64)]) -> io::Result<W> {
    let mut tar = Builder::new(out);
    for member in &args.members {
        if member
            .components()
            .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
        {
            return Err(io::Error::other(format!(
                "{}: expected a relative path within the source directory",
                member.display()
            )));
        }
        append(&mut tar, &args.directory, member, exclude)?;
    }
    tar.into_inner()
}

fn contents(out: impl Write, args: &Args, exclude: &[(u64, u64)]) -> io::Result<()> {
    let mut out = BufWriter::new(out);
    if args.gzip {
        let gzip = flate2::write::GzEncoder::new(&mut out, flate2::Compression::default());
        write(gzip, args, exclude)?.finish()?;
    } else {
        write(&mut out, args, exclude)?;
    }
    out.flush()
}

pub fn archive(args: &Args) -> io::Result<()> {
    if args.members.is_empty() {
        return Err(io::Error::other("supply a file or directory to archive"));
    }
    if args.file == Path::new("-") {
        let output = cli_archive::redirected_stdout_identity()?;
        return contents(io::stdout().lock(), args, output.as_slice());
    }
    let directory = args
        .file
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let destination =
        cli_archive::Destination::inspect(&args.file, cli_archive::ArchiveOperation::Create)?;
    let mut output = tempfile::NamedTempFile::new_in(directory)?;
    let mut exclude = vec![identity(&output.as_file().metadata()?)];
    if let Ok(existing) = fs::metadata(&args.file) {
        exclude.push(identity(&existing));
    }
    contents(output.as_file_mut(), args, &exclude)?;
    destination.publish(output, directory, &args.file)
}
