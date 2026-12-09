mod script;
use clap::{CommandFactory, FromArgMatches, Parser};
use cli_schema::Schema;
use script::{Flow, Instruction};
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

fn process(
    input: impl IntoIterator<Item = io::Result<Box<dyn BufRead>>>,
    program: &mut [Instruction],
    quiet: bool,
    out: &mut impl Write,
) -> io::Result<()> {
    let lookahead = program.iter().any(Instruction::needs_last);
    let mut hold = Vec::new();
    let mut number = 0_usize;
    let mut needs_separator = false;
    let mut apply = |mut line: Vec<u8>, last: bool| -> io::Result<bool> {
        number = number.saturating_add(1);
        let terminated = line.last() == Some(&b'\n');
        if terminated {
            line.pop();
        }
        let mut emit = |text: &[u8], force: bool| -> io::Result<()> {
            if needs_separator {
                out.write_all(b"\n")?;
            }
            out.write_all(text)?;
            if terminated || force {
                out.write_all(b"\n")?;
            }
            needs_separator = !(terminated || force);
            Ok(())
        };
        let flow = script::run(program, number, last, &mut line, &mut hold, &mut emit)?;
        if !quiet && !matches!(flow, Flow::Delete) {
            emit(&line, false)?;
        }
        Ok(matches!(flow, Flow::Quit))
    };
    let mut pending = None;
    for reader in input {
        let mut reader = reader?;
        let mut line = Vec::new();
        while reader.read_until(b'\n', &mut line)? > 0 {
            if lookahead {
                if let Some(previous) = pending.replace(std::mem::take(&mut line))
                    && apply(previous, false)?
                {
                    return Ok(());
                }
            } else if apply(std::mem::take(&mut line), false)? {
                return Ok(());
            }
        }
    }
    if let Some(last) = pending {
        apply(last, true)?;
    }
    Ok(())
}

fn backup(path: &Path, suffix: &OsString) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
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
        if let Some(suffix) = args.in_place {
            if files.is_empty() || files.iter().any(|p| p == Path::new("-")) {
                return Err(io::Error::other("in-place editing requires file operands"));
            }
            for file in files {
                for instruction in &mut program {
                    instruction.reset();
                }
                let source = fs::File::open(&file)?;
                let metadata = source.metadata()?;
                if !metadata.is_file() {
                    return Err(io::Error::other("in-place editing requires regular files"));
                }
                let mut temp = tempfile::NamedTempFile::new_in(
                    file.parent().unwrap_or_else(|| Path::new(".")),
                )?;
                {
                    let mut out = io::BufWriter::new(temp.as_file_mut());
                    let reader: Box<dyn BufRead> = Box::new(io::BufReader::new(source));
                    process([Ok(reader)], &mut program, args.quiet, &mut out)?;
                    out.flush()?;
                }
                temp.as_file().set_permissions(metadata.permissions())?;
                if !suffix.is_empty() {
                    let backup_path = backup(&file, &suffix);
                    let mut saved = tempfile::NamedTempFile::new_in(
                        backup_path.parent().unwrap_or_else(|| Path::new(".")),
                    )?;
                    io::copy(&mut fs::File::open(&file)?, saved.as_file_mut())?;
                    saved.as_file().set_permissions(metadata.permissions())?;
                    saved.persist(backup_path).map_err(|e| e.error)?;
                }
                temp.persist(&file).map_err(|e| e.error)?;
            }
        } else {
            let mut out = io::BufWriter::new(io::stdout().lock());
            process(
                cli_input::named_inputs(&files).map(|(_, reader)| reader),
                &mut program,
                args.quiet,
                &mut out,
            )?;
            out.flush()?;
        }
        Ok(ExitCode::SUCCESS)
    })
}
