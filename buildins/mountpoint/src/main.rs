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

fn mounted(path: &Path, meta: &fs::Metadata) -> io::Result<bool> {
    let target = fs::canonicalize(path)?;
    #[cfg(target_os = "linux")]
    if let Ok(mounts) = cli_mounts::list() {
        return Ok(mounts.iter().any(|mount| mount.target == target));
    }
    #[cfg(target_os = "macos")]
    if let Ok(mount) = cli_mounts::containing(&target, &[]) {
        return Ok(mount.target == target);
    }
    let parent = fs::metadata(target.parent().unwrap_or(&target))?;
    Ok(meta.dev() != parent.dev() || meta.ino() == parent.ino())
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
    let matched = !meta.is_symlink() && mounted(&args.path, &meta)?;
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
