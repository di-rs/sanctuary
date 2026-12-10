use clap::Parser;
use cli_schema::Schema;
use std::{
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(value_name = "FILE", help = "Read login records from FILE")]
    file: Option<PathBuf>,
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let mut names = Vec::new();
        cli_utmp::visit(args.file.as_deref(), |record| {
            names.push(record.user.to_vec());
            Ok(())
        })?;
        names.sort_unstable();
        let mut out = io::BufWriter::new(io::stdout().lock());
        for (index, name) in names.iter().enumerate() {
            if index != 0 {
                out.write_all(b" ")?;
            }
            out.write_all(name)?;
        }
        if !names.is_empty() {
            out.write_all(b"\n")?;
        }
        out.flush()?;
        Ok(ExitCode::SUCCESS)
    })
}
