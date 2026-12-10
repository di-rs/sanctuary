use clap::{
    Parser,
    builder::{OsStringValueParser, TypedValueParser},
};
use cli_schema::Schema;
use std::{fs, io, path::PathBuf, process::ExitCode};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short = 'p', long, help = "Remove each empty parent of the operand")]
    parents: bool,
    #[arg(long, help = "Ignore failures caused by nonempty directories")]
    ignore_fail_on_non_empty: bool,
    #[arg(value_parser = OsStringValueParser::new().map(PathBuf::from), required = true, value_name = "DIRECTORY")]
    directories: Vec<PathBuf>,
}

fn main() -> ExitCode {
    Args::run(|| {
        let args = Args::parse();
        let mut status = ExitCode::SUCCESS;
        for directory in &args.directories {
            for path in directory.ancestors() {
                if let Err(error) = fs::remove_dir(path) {
                    if !args.ignore_fail_on_non_empty
                        || error.kind() != io::ErrorKind::DirectoryNotEmpty
                    {
                        eprintln!("rmdir: {}: {error}", path.display());
                        status = ExitCode::FAILURE;
                    }
                    break;
                }
                if !args.parents
                    || path
                        .parent()
                        .is_none_or(|parent| parent.as_os_str().is_empty())
                {
                    break;
                }
            }
        }
        status
    })
}
