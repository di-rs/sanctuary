use clap::Parser;
use cli_schema::Schema;
use std::{
    fs::{File, OpenOptions},
    io,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short, long, requires = "files", help = "Flush file data")]
    data: bool,
    #[cfg(target_os = "linux")]
    #[arg(
        short,
        long = "file-system",
        conflicts_with = "data",
        help = "Flush the filesystem containing each file"
    )]
    filesystem: bool,
    #[arg(value_name = "FILE", help = "Files to synchronize")]
    files: Vec<PathBuf>,
}

impl Args {
    fn sync_file(&self, path: &Path) -> io::Result<()> {
        let open = |write: bool| {
            OpenOptions::new()
                .read(!write)
                .write(write)
                .custom_flags(nix::libc::O_NONBLOCK)
                .open(path)
        };
        let file = match open(false) {
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => open(true)?,
            result => result?,
        };
        #[cfg(target_os = "linux")]
        if self.filesystem {
            return Ok(nix::unistd::syncfs(file)?);
        }
        if self.data {
            file.sync_data()
        } else {
            File::sync_all(&file)
        }
    }
}

fn main() -> ExitCode {
    Args::run(|| {
        let args = Args::parse();
        if args.files.is_empty() {
            nix::unistd::sync();
        }
        let mut status = ExitCode::SUCCESS;
        for file in &args.files {
            if let Err(error) = args.sync_file(file) {
                eprintln!("sync: {}: {error}", file.display());
                status = ExitCode::FAILURE;
            }
        }
        status
    })
}
