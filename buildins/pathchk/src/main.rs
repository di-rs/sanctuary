use clap::Parser;
use cli_schema::Schema;
use nix::unistd::{PathconfVar, pathconf};
use std::{
    fs, io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(
        short = 'p',
        help = "Check portable POSIX characters and length limits"
    )]
    portable: bool,
    #[arg(
        short = 'P',
        help = "Reject empty names and components beginning with a dash"
    )]
    special: bool,
    #[arg(long, help = "Perform both portable and special-component checks")]
    portability: bool,
    #[arg(
        required = true,
        value_name = "NAME",
        help = "Paths to check; files need not exist"
    )]
    names: Vec<std::ffi::OsString>,
}

fn display(bytes: &[u8]) -> String {
    format!("'{}'", String::from_utf8_lossy(bytes))
}

fn bound(bytes: &[u8], limit: usize, label: &str) -> Result<(), String> {
    if bytes.len() > limit {
        Err(format!(
            "limit {limit} exceeded by length {} of {label} {}",
            bytes.len(),
            display(bytes)
        ))
    } else {
        Ok(())
    }
}

fn host_limit(path: &Path, var: PathconfVar) -> Result<Option<usize>, String> {
    pathconf(path, var)
        .map_err(|error| format!("{}: {error}", path.display()))?
        .map(usize::try_from)
        .transpose()
        .map_err(|error| error.to_string())
}

fn check(path: &Path, portable: bool, special: bool) -> Result<(), String> {
    let bytes = path.as_os_str().as_bytes();
    if bytes.is_empty() {
        return Err(if portable || special {
            "empty file name".into()
        } else {
            "'': No such file or directory".into()
        });
    }
    let parts = || {
        bytes
            .split(|&byte| byte == b'/')
            .filter(|part| !part.is_empty())
    };
    if special && parts().any(|part| part.starts_with(b"-")) {
        return Err(format!(
            "leading '-' in a component of file name {}",
            display(bytes)
        ));
    }
    if portable {
        if let Some(&bad) = bytes.iter().find(|byte| {
            !(byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'.' | b'_' | b'-'))
        }) {
            return Err(format!(
                "non-portable character {} in file name {}",
                display(&[bad]),
                display(bytes)
            ));
        }
        bound(bytes, 255, "file name")?;
        for part in parts() {
            bound(part, 14, "file name component")?;
        }
        return Ok(());
    }
    let mut parent = if path.is_absolute() {
        PathBuf::from("/")
    } else {
        PathBuf::from(".")
    };
    if let Some(max) = host_limit(&parent, PathconfVar::PATH_MAX)? {
        bound(bytes, max.saturating_sub(1), "file name")?;
    }
    let mut max = host_limit(&parent, PathconfVar::NAME_MAX)?;
    let mut existing = true;
    for part in parts() {
        if let Some(limit) = max {
            bound(part, limit, "file name component")?;
        }
        parent.push(std::ffi::OsStr::from_bytes(part));
        if existing {
            match fs::metadata(&parent) {
                Ok(meta) if meta.is_dir() => {
                    max = host_limit(&parent, PathconfVar::NAME_MAX)?;
                }
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => existing = false,
                Err(error) => return Err(format!("{}: {error}", path.display())),
            }
        }
    }
    if bytes.ends_with(b"/")
        && let Err(error) = fs::metadata(path)
        && error.kind() != io::ErrorKind::NotFound
    {
        return Err(format!("{}: {error}", path.display()));
    }
    Ok(())
}

fn main() -> ExitCode {
    Args::run(|| {
        let args = Args::parse();
        let mut status = ExitCode::SUCCESS;
        for name in args.names {
            if let Err(error) = check(
                Path::new(&name),
                args.portable || args.portability,
                args.special || args.portability,
            ) {
                eprintln!("pathchk: {error}");
                status = ExitCode::FAILURE;
            }
        }
        status
    })
}
