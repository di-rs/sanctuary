use clap::Parser;
use cli_schema::Schema;
use std::{
    fs::OpenOptions,
    io::{self, Seek, Write},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short, long, help = "Append to the destination")]
    append: bool,
    #[arg(value_name = "FILE", help = "Destination (default: standard output)")]
    file: Option<PathBuf>,
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let mut buffered = tempfile::spooled_tempfile(1024 * 1024);
        io::copy(&mut io::stdin().lock(), &mut buffered)?;
        buffered.rewind()?;
        let mut output: Box<dyn Write> = match args.file {
            Some(path) => Box::new(
                OpenOptions::new()
                    .create(true)
                    .write(true)
                    .truncate(!args.append)
                    .append(args.append)
                    .open(&path)
                    .map_err(|error| io::Error::other(format!("{}: {error}", path.display())))?,
            ),
            None => Box::new(io::stdout().lock()),
        };
        io::copy(&mut buffered, &mut output)?;
        output.flush()?;
        Ok(ExitCode::SUCCESS)
    })
}
