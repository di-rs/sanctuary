use std::{
    fs::File,
    io::{self, BufReader, BufWriter, Write},
    path::Path,
};

mod cli;
use crate::cli::Cli;
use tail::{print_bytes, print_file_lines, print_stream_bytes, print_stream_lines};

fn main() -> std::process::ExitCode {
    cli_log::run("tail", |cli| match run(&cli) {
        Ok(failed) => i32::from(failed),
        Err(e) => {
            cli_log::diagnostic!("Error: {e}");
            exitcode::DATAERR
        }
    })
}

fn open_input(path: &Path) -> io::Result<(File, u64)> {
    let file = if path == Path::new("-") {
        #[cfg(unix)]
        let descriptor = std::os::fd::AsFd::as_fd(&io::stdin()).try_clone_to_owned()?;
        #[cfg(windows)]
        let descriptor =
            std::os::windows::io::AsHandle::as_handle(&io::stdin()).try_clone_to_owned()?;
        File::from(descriptor)
    } else {
        File::open(path)?
    };
    let metadata = file.metadata()?;
    if metadata.is_dir() {
        return Err(io::ErrorKind::IsADirectory.into());
    }
    // Linux sysfs attributes can report a page-long extent with only a few readable bytes.
    // Probe blockless files without changing the offset inherited through redirected stdin.
    #[cfg(target_os = "linux")]
    if metadata.is_file() && metadata.len() > 0 {
        use std::os::unix::fs::{FileExt, MetadataExt};
        if metadata.blocks() == 0 && file.read_at(&mut [0], metadata.len().saturating_sub(1))? == 0
        {
            return Ok((file, 0));
        }
    }
    let length = if metadata.is_file() {
        metadata.len()
    } else {
        0
    };
    Ok((file, length))
}

fn run(cli: &Cli) -> io::Result<bool> {
    let mut failed = false;
    let mut writer = BufWriter::new(io::stdout().lock());
    for (index, path) in cli.files.iter().enumerate() {
        let (file, length) = match open_input(path) {
            Ok(input) => input,
            Err(error) => {
                failed = true;
                cli_log::diagnostic!("{}: {error}", path.display());
                continue;
            }
        };
        if !cli.quiet && cli.files.len() > 1 {
            let separator = if index > 0 { "\n" } else { "" };
            writeln!(writer, "{separator}==> {} <==", path.display())?;
        }
        match (cli.bytes, length) {
            (Some(count), 0) => print_stream_bytes(BufReader::new(file), &mut writer, count)?,
            (None, 0) => print_stream_lines(BufReader::new(file), &mut writer, cli.lines)?,
            (Some(count), end) => print_bytes(file, &mut writer, count, end)?,
            (None, end) => print_file_lines(file, &mut writer, cli.lines, end)?,
        }
    }
    writer.flush()?;
    Ok(failed)
}
