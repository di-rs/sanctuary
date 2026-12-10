use clap::Parser;
use cli_schema::Schema;
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::{FileTypeExt, MetadataExt},
    path::{Path, PathBuf},
    process::ExitCode,
};
#[derive(Parser, Schema)]
#[command(version, about)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "The util-linux options separately control output and symbolic-link lookup"
)]
struct Args {
    #[arg(short,long,help="Suppress status text and diagnostics",conflicts_with_all=["fs_devno","devno"])]
    quiet: bool,
    #[arg(
        short = 'd',
        long,
        help = "Print the mount's major and minor device numbers",
        conflicts_with = "devno"
    )]
    fs_devno: bool,
    #[arg(
        short = 'x',
        long,
        help = "Print the major and minor numbers of a block device"
    )]
    devno: bool,
    #[arg(long, help = "Check the final symbolic link itself")]
    nofollow: bool,
    #[arg(value_name = "PATH", help = "Path or block device to inspect")]
    path: PathBuf,
}

#[cfg(any(target_os = "linux", test))]
fn listed_mount(target: &Path, table: io::Result<Vec<cli_mounts::Mount>>) -> io::Result<bool> {
    Ok(table?.iter().any(|entry| entry.target == target))
}

fn mounted(path: &Path) -> io::Result<bool> {
    let target = fs::canonicalize(path)?;
    #[cfg(target_os = "linux")]
    {
        listed_mount(&target, cli_mounts::list())
    }
    #[cfg(target_os = "macos")]
    {
        Ok(cli_mounts::containing(&target, &[])?.target == target)
    }
}

fn run(args: &Args, output: &mut impl Write) -> io::Result<ExitCode> {
    let meta = if args.nofollow {
        fs::symlink_metadata(&args.path)?
    } else {
        fs::metadata(&args.path)?
    };
    if args.devno {
        if !meta.file_type().is_block_device() {
            eprintln!("{} is not a block device", args.path.display());
            return Ok(ExitCode::from(32));
        }
        let (major, minor) = cli_mounts::device_numbers(meta.rdev());
        writeln!(output, "{major}:{minor}")?;
        return Ok(ExitCode::SUCCESS);
    }
    let matched = !meta.is_symlink() && mounted(&args.path)?;
    if matched && args.fs_devno {
        let (major, minor) = cli_mounts::device_numbers(meta.dev());
        writeln!(output, "{major}:{minor}")?;
    } else if !args.quiet && !args.fs_devno {
        output.write_all(args.path.as_os_str().as_encoded_bytes())?;
        output.write_all(if matched {
            b" is a mountpoint\n"
        } else {
            b" is not a mountpoint\n"
        })?;
    }
    Ok(if matched {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(32)
    })
}

fn main() -> ExitCode {
    Args::run(|| {
        let args = Args::parse();
        match run(&args, &mut io::stdout().lock()) {
            Ok(code) => code,
            Err(error) => {
                if !args.quiet {
                    eprintln!("mountpoint: {}: {error}", args.path.display());
                }
                ExitCode::FAILURE
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguishes_mount_records_from_lookup_errors() -> io::Result<()> {
        // A bind mount may share its parent's device. Its exact target is the discriminator.
        let target = Path::new("/data/bind");
        let entry = cli_mounts::Mount {
            source: "/dev/root".into(),
            kind: "ext4".into(),
            target: target.into(),
        };
        let missing = io::ErrorKind::PermissionDenied;
        if !listed_mount(target, Ok(vec![entry.clone()]))?
            || listed_mount(Path::new("/data"), Ok(vec![entry]))?
            || listed_mount(target, Err(missing.into()))
                .err()
                .map(|error| error.kind())
                != Some(missing)
        {
            return Err(io::Error::other(
                "expected an exact bind target and the original table error",
            ));
        }
        Ok(())
    }
}
