mod format;

use clap::Parser;
use cli_schema::Schema;
use format::Archive;
use std::{
    ffi::OsStr,
    fs::{self, File},
    io::{self, BufWriter, Read, Write},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        value_name = "OPERATION",
        allow_hyphen_values = true,
        help = "q append, r replace, d delete, t list, p print, x extract; c suppresses the creation notice D selects deterministic headers, S suppresses a symbol index"
    )]
    operation: String,
    #[arg(value_name = "ARCHIVE", help = "Unix archive path")]
    archive: PathBuf,
    #[arg(
        value_name = "MEMBER",
        help = "Input paths for append/replace, or member names to select"
    )]
    members: Vec<PathBuf>,
}

fn basename(path: &Path) -> io::Result<&OsStr> {
    path.file_name()
        .ok_or_else(|| io::Error::other(format!("{}: missing file name", path.display())))
}

fn open_existing(path: &Path) -> io::Result<Option<Archive>> {
    match File::open(path) {
        Ok(file) => Archive::read(file).map(Some),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn append_path<W: Write>(output: &mut W, path: &Path) -> io::Result<()> {
    let before = fs::symlink_metadata(path)?;
    if !before.is_file() {
        return Err(io::Error::other(format!(
            "{}: expected a regular file",
            path.display()
        )));
    }
    let mut input = File::open(path)?;
    let meta = input.metadata()?;
    if (before.dev(), before.ino()) != (meta.dev(), meta.ino()) {
        return Err(io::Error::other("file changed during archiving"));
    }
    format::append(
        output,
        basename(path)?.as_encoded_bytes(),
        meta.mode(),
        meta.len(),
        |out| {
            if io::copy(&mut Read::by_ref(&mut input).take(meta.len()), out)? == meta.len() {
                Ok(())
            } else {
                Err(io::Error::other("file changed during archiving"))
            }
        },
    )
}

fn read(args: &Args, operation: u8) -> io::Result<()> {
    let mut archive = Archive::read(File::open(&args.archive)?)?;
    // ar members have plain basenames and never create parent directories.
    cli_archive::extract_to(File::open(".")?, 0, 0, |extractor| {
        let mut selected = vec![false; args.members.len()];
        let mut output = BufWriter::new(io::stdout().lock());
        for entry in &archive.entries {
            let mut matched = args.members.is_empty();
            for (operand, found) in args.members.iter().zip(&mut selected) {
                if basename(operand)? == entry.name {
                    *found = true;
                    matched = true;
                }
            }
            if matched {
                match operation {
                    b't' => {
                        output.write_all(entry.name.as_os_str().as_encoded_bytes())?;
                        output.write_all(b"\n")?;
                    }
                    b'p' => format::contents(&mut archive.file, entry, &mut output)?,
                    _ => {
                        if entry.name.file_name() != Some(entry.name.as_os_str()) {
                            return Err(io::Error::other(
                                "ar extraction requires a plain member name",
                            ));
                        }
                        extractor.extract(
                            &entry.name,
                            cli_archive::Member::File(entry.mode),
                            false,
                            |out| format::contents(&mut archive.file, entry, out),
                        )?;
                    }
                }
            }
        }
        output.flush()?;
        check_requested(&args.members, &selected)
    })
}

fn check_requested(names: &[PathBuf], found: &[bool]) -> io::Result<()> {
    if let Some((name, _)) = names.iter().zip(found).find(|(_, f)| !**f) {
        return Err(io::Error::other(format!(
            "{}: member not found",
            name.display()
        )));
    }
    Ok(())
}

fn update(args: &Args, operation: u8) -> io::Result<()> {
    let previous = open_existing(&args.archive)?;
    let existed = previous.is_some();
    if (!existed && operation == b'd') || previous.as_ref().is_some_and(|a| a.indexed) {
        return Err(io::Error::other(
            "updating requires a data archive without a symbol table",
        ));
    }
    let parent = args
        .archive
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    let mut output = BufWriter::new(temp.as_file_mut());
    output.write_all(format::MAGIC)?;
    let mut used = vec![false; args.members.len()];
    let operands = args
        .members
        .iter()
        .map(|p| basename(p))
        .collect::<io::Result<Vec<_>>>()?;
    if let Some(mut old) = previous {
        for entry in &old.entries {
            let replace = if operation == b'q' {
                None
            } else {
                operands.iter().zip(&mut used).zip(&args.members).find_map(
                    |((name, used), path)| {
                        if !*used && *name == entry.name {
                            *used = true;
                            Some(path)
                        } else {
                            None
                        }
                    },
                )
            };
            if let Some(path) = replace {
                if operation == b'r' {
                    append_path(&mut output, path)?;
                }
            } else {
                format::append(
                    &mut output,
                    entry.name.as_os_str().as_encoded_bytes(),
                    entry.mode,
                    entry.size,
                    |out| format::contents(&mut old.file, entry, out),
                )?;
            }
        }
    }
    if operation == b'd' {
        check_requested(&args.members, &used)?;
    } else {
        for (path, used) in args.members.iter().zip(used) {
            if !used {
                append_path(&mut output, path)?;
            }
        }
    }
    output.flush()?;
    drop(output);
    if existed {
        temp.as_file()
            .set_permissions(fs::metadata(&args.archive)?.permissions())?;
        temp.persist(&args.archive)?;
    } else {
        let mode = 0o666 & !cli_mode::process_mask();
        temp.as_file()
            .set_permissions(fs::Permissions::from_mode(mode))?;
        temp.persist_noclobber(&args.archive)?;
        if !args.operation.contains('c') {
            eprintln!("ar: creating {}", args.archive.display());
        }
    }
    Ok(())
}

fn run(args: &Args) -> io::Result<()> {
    let mut operation = None;
    for flag in args.operation.trim_start_matches('-').bytes() {
        match flag {
            b'c' | b'D' | b'S' => (),
            b'q' | b'r' | b'd' | b'p' | b't' | b'x' if operation.is_none() => {
                operation = Some(flag);
            }
            _ => return Err(io::Error::other("unsupported or conflicting ar operations")),
        }
    }
    let action = operation.ok_or_else(|| io::Error::other("missing ar operation"))?;
    if matches!(action, b'q' | b'r' | b'd') {
        update(args, action)
    } else {
        read(args, action)
    }
}

fn main() -> ExitCode {
    Args::run(|| match run(&Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ar: {error}");
            ExitCode::from(1)
        }
    })
}
