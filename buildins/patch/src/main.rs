mod files;
mod unified;

use clap::Parser;
use cli_schema::Schema;
use std::{
    collections::HashSet,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};
use unified::invalid;

#[derive(Parser, Schema)]
#[command(version, about)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Independent patch command switches"
)]
struct Args {
    #[arg(
        short = 'p',
        long = "strip",
        value_name = "NUM",
        help = "Strip NUM leading components from header paths"
    )]
    strip: Option<usize>,
    #[arg(
        short = 'i',
        long = "input",
        value_name = "PATCH",
        help = "Read unified diff from PATCH instead of stdin"
    )]
    input: Option<PathBuf>,
    #[arg(
        short = 'd',
        long = "directory",
        value_name = "DIR",
        help = "Use DIR as the patch root"
    )]
    directory: Option<PathBuf>,
    #[arg(
        short = 'o',
        long = "output",
        value_name = "FILE",
        help = "Write the single patched result to FILE or stdout (-)"
    )]
    output: Option<PathBuf>,
    #[arg(short = 'R', long, help = "Apply each change in reverse")]
    reverse: bool,
    #[arg(
        short = 's',
        long,
        visible_alias = "silent",
        help = "Suppress progress output"
    )]
    quiet: bool,
    #[arg(short = 'C', long, help = "Check all changes without writing files")]
    dry_run: bool,
    #[arg(short = 'u', long, help = "Read unified diff format")]
    unified: bool,
    #[arg(short = 't', long, help = "Apply noninteractively")]
    batch: bool,
    #[arg(
        value_name = "ORIGINAL",
        help = "Override the target filename for a single patch"
    )]
    original: Option<PathBuf>,
    #[arg(
        value_name = "PATCHFILE",
        conflicts_with = "input",
        help = "File containing the diff"
    )]
    patchfile: Option<PathBuf>,
}

struct Edit {
    path: PathBuf,
    original: Option<files::Original>,
    data: Option<Vec<u8>>,
}

fn prepare(change: &unified::Patch<'_>, args: &Args) -> io::Result<Edit> {
    let (old, new) = if args.reverse {
        (change.after, change.before)
    } else {
        (change.before, change.after)
    };
    let null = Path::new("/dev/null");
    let creating = old == null;
    let removing = new == null;
    if creating && removing {
        return Err(invalid("both patch paths are /dev/null"));
    }
    let old_path = if creating {
        None
    } else {
        Some(files::header_path(old, args.strip)?)
    };
    let new_path = if removing {
        None
    } else {
        Some(files::header_path(new, args.strip)?)
    };
    let first = args
        .original
        .as_ref()
        .or(old_path.as_ref())
        .or(new_path.as_ref())
        .ok_or_else(|| invalid("missing patch target"))?;
    let mut path = first.clone();
    let mut original = files::read(&path)?;
    if original.is_none()
        && args.original.is_none()
        && !creating
        && let Some(alt) = new_path
        && alt != path
    {
        path = alt;
        original = files::read(&path)?;
    }
    if creating == original.is_some() {
        return Err(io::Error::other(format!(
            "{}: {}",
            path.display(),
            if creating {
                "already exists"
            } else {
                "missing input file"
            }
        )));
    }
    let data = change.apply(
        original.as_ref().map_or(&[], |o| o.bytes.as_slice()),
        args.reverse,
    )?;
    if removing && !data.is_empty() {
        return Err(invalid("deletion leaves content in the file"));
    }
    Ok(Edit {
        path,
        original,
        data: (!removing).then_some(data),
    })
}

fn execute(args: &Args) -> io::Result<()> {
    if let Some(root) = &args.directory {
        std::env::set_current_dir(root)?;
    }
    let input = if let Some(path) = args
        .input
        .as_ref()
        .or(args.patchfile.as_ref())
        .filter(|p| p.as_path() != Path::new("-"))
    {
        fs::read(path)?
    } else {
        let mut data = Vec::new();
        io::stdin().lock().read_to_end(&mut data)?;
        data
    };
    let patches = unified::parse(&input)?;
    if patches.len() > 1 && (args.original.is_some() || args.output.is_some()) {
        return Err(invalid("file override requires a single patch"));
    }
    let mut paths = HashSet::new();
    let mut edits = Vec::new();
    for patch in patches {
        let edit = prepare(&patch, args)?;
        if !paths.insert(edit.path.clone()) {
            return Err(invalid("multiple patches name the same file"));
        }
        edits.push(edit);
    }
    let mask = cli_mode::process_mask();
    let mut out = io::stdout().lock();
    for edit in edits {
        let stream = args.output.as_deref() == Some(Path::new("-"));
        if !args.quiet {
            let action = if args.dry_run { "checking" } else { "patching" };
            let mut err = io::stderr().lock();
            let progress: &mut dyn Write = if stream { &mut err } else { &mut out };
            if let Some(dest) = args.output.as_ref().filter(|dest| **dest != edit.path) {
                writeln!(
                    progress,
                    "{action} file {} (read from {})",
                    dest.display(),
                    edit.path.display()
                )?;
            } else {
                writeln!(progress, "{action} file {}", edit.path.display())?;
            }
        }
        if stream {
            out.write_all(edit.data.as_deref().unwrap_or_default())?;
        } else if !args.dry_run {
            if let Some(dest) = &args.output {
                let data = edit.data.as_deref().unwrap_or_default();
                let existing = files::read(dest)?;
                files::publish(dest, Some(data), existing.as_ref(), mask)?;
            } else {
                files::publish(
                    &edit.path,
                    edit.data.as_deref(),
                    edit.original.as_ref(),
                    mask,
                )?;
            }
        }
    }
    out.flush()
}

fn main() -> ExitCode {
    Args::run(|| match execute(&Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("patch: {err}");
            if err.kind() == io::ErrorKind::InvalidData {
                ExitCode::from(2)
            } else {
                ExitCode::FAILURE
            }
        }
    })
}
