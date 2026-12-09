use clap::Parser;
use cli_schema::Schema;
use memchr::memmem::FinderRev;
use std::{
    ffi::OsString,
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short, long, help = "Attach each separator to the following record")]
    before: bool,
    #[arg(
        short,
        long,
        value_name = "STRING",
        default_value = "\n",
        help = "Use a literal separator (empty selects NUL)"
    )]
    separator: OsString,
    #[arg(
        value_name = "FILE",
        help = "Files to reverse separately, or - for standard input"
    )]
    files: Vec<PathBuf>,
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let separator = if args.separator.is_empty() {
            &[0][..]
        } else {
            args.separator.as_encoded_bytes()
        };
        let finder = FinderRev::new(separator);
        let mut out = io::BufWriter::new(io::stdout().lock());
        cli_input::for_each(&args.files, |input| {
            let mut data = Vec::new();
            input.read_to_end(&mut data)?;
            let mut end = data.len();
            for start in finder.rfind_iter(&data) {
                let split = if args.before {
                    start
                } else {
                    start.saturating_add(separator.len())
                };
                if let Some(record) = data.get(split..end) {
                    out.write_all(record)?;
                }
                end = split;
            }
            if let Some(first) = data.get(..end) {
                out.write_all(first)?;
            }
            Ok(())
        })?;
        out.flush()?;
        Ok(ExitCode::SUCCESS)
    })
}
