use clap::{
    Parser,
    builder::{OsStringValueParser, TypedValueParser},
};
use cli_schema::Schema;
use std::{
    env,
    ffi::{OsStr, OsString},
    fs::Permissions,
    io::{self, Write},
    os::unix::{ffi::OsStrExt, fs::PermissionsExt},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short = 'd', long, help = "Create a directory instead of a file")]
    directory: bool,
    #[arg(
        short = 'p',
        long,
        value_name = "DIR",
        value_parser = OsStringValueParser::new().map(PathBuf::from),
        help = "Create the name under this directory"
    )]
    tmpdir: Option<PathBuf>,
    #[arg(
        long,
        value_name = "TEXT",
        help = "Append a suffix to the generated name"
    )]
    suffix: Option<OsString>,
    #[arg(short = 'q', long, help = "Suppress creation diagnostics")]
    quiet: bool,
    #[arg(value_name = "TEMPLATE", value_parser = OsStringValueParser::new().map(PathBuf::from))]
    template: Option<PathBuf>,
}

fn create(args: &Args) -> io::Result<()> {
    let template = args
        .template
        .as_deref()
        .unwrap_or_else(|| Path::new("tmp.XXXXXXXXXX"));
    let invalid = |message| io::Error::new(io::ErrorKind::InvalidInput, message);
    let name = template
        .as_os_str()
        .as_bytes()
        .rsplit(|&b| b == b'/')
        .next()
        .unwrap_or_default();
    let end = name
        .iter()
        .rposition(|&b| b == b'X')
        .ok_or_else(|| invalid("template requires at least three consecutive Xs"))?
        .saturating_add(1);
    let (front, implicit_suffix) = name.split_at(end);
    let count = front.iter().rev().take_while(|&&b| b == b'X').count();
    if count < 3 {
        return Err(invalid("template requires at least three consecutive Xs"));
    }
    if args.suffix.is_some() && !implicit_suffix.is_empty() {
        return Err(invalid("template must end in X with --suffix"));
    }
    let suffix = args
        .suffix
        .as_deref()
        .unwrap_or_else(|| OsStr::from_bytes(implicit_suffix));
    if suffix.as_bytes().contains(&b'/') {
        return Err(invalid("suffix cannot contain a slash"));
    }
    let base = args
        .tmpdir
        .as_ref()
        .map(|dir| {
            if dir.as_os_str().is_empty() {
                env::temp_dir()
            } else {
                dir.clone()
            }
        })
        .or_else(|| args.template.is_none().then(env::temp_dir));
    if base.is_some() && template.is_absolute() {
        return Err(invalid("template must be relative with --tmpdir"));
    }
    let parent = base
        .unwrap_or_default()
        .join(template.parent().unwrap_or_else(|| Path::new("")));
    let dir = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent.as_path()
    };
    let (prefix, _) = front.split_at(end.saturating_sub(count));
    let mut builder = tempfile::Builder::new();
    builder
        .prefix(OsStr::from_bytes(prefix))
        .rand_bytes(count)
        .suffix(suffix);
    let print = |path: &Path| -> io::Result<()> {
        let name = path
            .file_name()
            .ok_or_else(|| invalid("temporary entry has no name"))?;
        let mut stdout = io::stdout().lock();
        stdout.write_all(parent.join(name).as_os_str().as_bytes())?;
        stdout.write_all(b"\n")?;
        stdout.flush()
    };
    if args.directory {
        let created = builder
            .permissions(Permissions::from_mode(0o700))
            .tempdir_in(dir)?;
        print(created.path())?;
        let _ = created.keep();
    } else {
        let created = builder
            .permissions(Permissions::from_mode(0o600))
            .tempfile_in(dir)?;
        print(created.path())?;
        created.keep()?;
    }
    Ok(())
}

fn main() -> ExitCode {
    Args::run(|| {
        let args = Args::parse();
        match create(&args) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                if !args.quiet || error.kind() == io::ErrorKind::InvalidInput {
                    eprintln!("mktemp: {error}");
                }
                ExitCode::FAILURE
            }
        }
    })
}
