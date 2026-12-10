mod script;
mod substitution;
use clap::{CommandFactory, FromArgMatches, Parser};
use cli_schema::Schema;
use script::{Flow, Instruction, Space};
use std::{
    ffi::OsString,
    fs,
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'n',
        long = "quiet",
        alias = "silent",
        help = "Suppress automatic printing"
    )]
    quiet: bool,
    #[arg(
        short = 'E',
        short_alias = 'r',
        long = "regexp-extended",
        help = "Use extended regular expressions"
    )]
    extended: bool,
    #[arg(
        short = 'e',
        long,
        value_name = "SCRIPT",
        help = "Append editing instructions"
    )]
    expression: Vec<String>,
    #[arg(
        short = 'f',
        long,
        value_name = "FILE",
        help = "Append instructions from FILE"
    )]
    file: Vec<PathBuf>,
    #[arg(short='i',long,num_args=0..=1,require_equals=true,default_missing_value="",value_name="SUFFIX",help="Replace input files, optionally saving a backup with SUFFIX")]
    in_place: Option<OsString>,
    #[arg(
        value_name = "OPERAND",
        help = "Script followed by input files, or just files when -e or -f is present"
    )]
    operands: Vec<OsString>,
}

fn opened<T>(result: io::Result<T>, path: &Path, status: &mut ExitCode) -> Option<T> {
    match result {
        Ok(input) => Some(input),
        Err(error) => {
            let message = error.to_string();
            let reason = message
                .rsplit_once(" (os error ")
                .map_or(message.as_str(), |(text, _)| text);
            let mut diagnostic = b"sed: can't read ".to_vec();
            diagnostic.extend_from_slice(path.as_os_str().as_encoded_bytes());
            diagnostic.extend_from_slice(b": ");
            diagnostic.extend_from_slice(reason.as_bytes());
            diagnostic.push(b'\n');
            let _ = io::stderr().lock().write_all(&diagnostic);
            *status = ExitCode::from(2);
            None
        }
    }
}

fn at_end(
    input: &mut impl Iterator<Item = Box<dyn BufRead>>,
    reader: &mut Box<dyn BufRead>,
) -> io::Result<bool> {
    while reader.fill_buf()?.is_empty() {
        let Some(next) = input.next() else {
            return Ok(true);
        };
        *reader = next;
    }
    Ok(false)
}

fn process(
    input: impl IntoIterator<Item = Box<dyn BufRead>>,
    program: &mut [Instruction],
    quiet: bool,
    out: &mut impl Write,
) -> io::Result<Flow> {
    let mut input = input.into_iter();
    let mut reader: Box<dyn BufRead> = Box::new(io::empty());
    let mut hold = Space::empty();
    let mut number = 0_usize;
    let mut needs_separator = false;
    let mut line = Space::empty();
    while !at_end(&mut input, &mut reader)? {
        line.bytes.clear();
        reader.read_until(b'\n', &mut line.bytes)?;
        number = number.saturating_add(1);
        line.terminated = line.bytes.last() == Some(&b'\n');
        if line.terminated {
            line.bytes.pop();
        }
        let mut emit = |text: &[u8], terminated: bool| -> io::Result<()> {
            if needs_separator {
                out.write_all(b"\n")?;
            }
            out.write_all(text)?;
            if terminated {
                out.write_all(b"\n")?;
            }
            needs_separator = !terminated;
            Ok(())
        };
        let flow = script::run(
            program,
            number,
            &mut || at_end(&mut input, &mut reader),
            &mut line,
            &mut hold,
            &mut emit,
        )?;
        if !quiet && !matches!(flow, Flow::Delete) {
            emit(&line.bytes, line.terminated)?;
        }
        if matches!(flow, Flow::Quit) {
            if needs_separator {
                out.write_all(b"\n")?;
            }
            return Ok(flow);
        }
    }
    Ok(Flow::Continue)
}

fn backup(path: &Path, suffix: &OsString) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

#[cfg(target_os = "linux")]
fn copy_access_acl(input: &fs::File, output: &fs::File) -> io::Result<()> {
    use xattr::FileExt;
    const ACCESS: &str = "system.posix_acl_access";
    let read = |file: &fs::File| match file.get_xattr(ACCESS) {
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

fn copy_file_metadata(output: &fs::File, input: &fs::File) -> io::Result<()> {
    let source = input.metadata()?;
    let mut permissions = source.permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt, fchown};
        if let Err(owner_error) = fchown(output, Some(source.uid()), Some(source.gid())) {
            if owner_error.kind() != io::ErrorKind::PermissionDenied {
                return Err(owner_error);
            }
            if let Err(group_error) = fchown(output, None, Some(source.gid()))
                && group_error.kind() != io::ErrorKind::PermissionDenied
            {
                return Err(group_error);
            }
            let actual = output.metadata()?;
            if actual.uid() != source.uid() || actual.gid() != source.gid() {
                permissions.set_mode(source.mode() & !0o6000);
            }
        }
    }
    #[cfg(target_os = "linux")]
    copy_access_acl(input, output)?;
    output.set_permissions(permissions)
}

fn replace_with_backup(
    output: tempfile::NamedTempFile,
    file: &Path,
    backup_path: &Path,
) -> io::Result<()> {
    let mut original = tempfile::TempPath::try_from_path(backup_path)?;
    original.disable_cleanup(true);
    fs::rename(file, backup_path)?;
    if let Err(error) = output.persist(file) {
        if let Err(restore) = original.persist_noclobber(file)
            && restore.error.kind() != io::ErrorKind::AlreadyExists
        {
            return Err(io::Error::other(format!(
                "{}; original retained at {}: {}",
                error.error,
                backup_path.display(),
                restore.error
            )));
        }
        return Err(error.error);
    }
    Ok(())
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let matches = Args::command().get_matches();
        let args = Args::from_arg_matches(&matches).map_err(io::Error::other)?;
        let mut operands = args.operands.into_iter();
        let mut sources: Vec<_> = matches
            .indices_of("expression")
            .into_iter()
            .flatten()
            .zip(args.expression)
            .collect();
        for (index, file) in matches
            .indices_of("file")
            .into_iter()
            .flatten()
            .zip(args.file)
        {
            sources.push((index, fs::read_to_string(file)?));
        }
        sources.sort_unstable_by_key(|entry| entry.0);
        let mut sources: Vec<_> = sources.into_iter().map(|(_, script)| script).collect();
        if sources.is_empty() {
            sources.push(
                operands
                    .next()
                    .ok_or_else(|| io::Error::other("missing editing script"))?
                    .into_string()
                    .map_err(|_| io::Error::other("script is not valid UTF-8"))?,
            );
        }
        let files: Vec<_> = operands.map(PathBuf::from).collect();
        let mut program = script::compile(&sources.join("\n"), args.extended)?;
        let mut status = ExitCode::SUCCESS;
        if let Some(suffix) = args.in_place {
            if files.is_empty() || files.iter().any(|p| p == Path::new("-")) {
                return Err(io::Error::other("in-place editing requires file operands"));
            }
            for file in files {
                for instruction in &mut program {
                    instruction.reset();
                }
                let Some(source) = opened(fs::File::open(&file), &file, &mut status) else {
                    continue;
                };
                if !source.metadata()?.is_file() {
                    return Err(io::Error::other("in-place editing requires regular files"));
                }
                let mut temp = tempfile::NamedTempFile::new_in(
                    file.parent().unwrap_or_else(|| Path::new(".")),
                )?;
                let flow = {
                    let mut out = io::BufWriter::new(temp.as_file_mut());
                    let reader: Box<dyn BufRead> =
                        Box::new(io::BufReader::new(source.try_clone()?));
                    let flow = process([reader], &mut program, args.quiet, &mut out)?;
                    out.flush()?;
                    flow
                };
                copy_file_metadata(temp.as_file(), &source)?;
                if suffix.is_empty() {
                    temp.persist(&file).map_err(|e| e.error)?;
                } else {
                    replace_with_backup(temp, &file, &backup(&file, &suffix))?;
                }
                if matches!(flow, Flow::Quit) {
                    break;
                }
            }
        } else {
            let mut out = io::BufWriter::new(io::stdout().lock());
            process(
                cli_input::named_inputs(&files).filter_map(|(name, reader)| {
                    opened(reader, name.unwrap_or_else(|| Path::new("-")), &mut status)
                }),
                &mut program,
                args.quiet,
                &mut out,
            )?;
            out.flush()?;
        }
        Ok(status)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_replacement_restores_the_original_name() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("input");
        let backup = dir.path().join("input.bak");
        fs::write(&path, "original")?;
        let output = tempfile::NamedTempFile::new_in(&dir)?;
        fs::remove_file(output.path())?;
        let result = replace_with_backup(output, &path, &backup);
        if !result.is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
            || fs::read(path)? != b"original"
            || backup.try_exists()?
        {
            return Err(io::Error::other(
                "failed replacement did not restore the original",
            ));
        }
        Ok(())
    }
}
