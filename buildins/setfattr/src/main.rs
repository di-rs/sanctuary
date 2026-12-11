use clap::Parser;
use cli_schema::Schema;
use std::{ffi::OsString, io, os::unix::ffi::OsStrExt, path::PathBuf, process::ExitCode};

#[derive(Parser, Schema)]
#[command(version, about, disable_help_flag = true)]
struct Args {
    #[arg(long, action = clap::ArgAction::Help)]
    help: Option<bool>,
    #[arg(
        short = 'n',
        long,
        conflicts_with = "remove",
        required_unless_present = "remove",
        help = "Attribute to set"
    )]
    name: Option<OsString>,
    #[arg(
        short = 'v',
        long,
        requires = "name",
        help = "Value in text, hex or base64 syntax"
    )]
    value: Option<OsString>,
    #[arg(short = 'x', long, help = "Attribute to remove")]
    remove: Option<OsString>,
    #[arg(short = 'h', long, help = "Operate on symbolic links themselves")]
    no_dereference: bool,
    #[arg(required = true, help = "Files to update")]
    files: Vec<PathBuf>,
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let value =
            match cli_fileattrs::decode_value(args.value.as_deref().unwrap_or_default().as_bytes())
            {
                Ok(value) => value,
                Err(err) => {
                    eprintln!("setfattr: {err}");
                    return Ok(ExitCode::FAILURE);
                }
            };
        let mut result = ExitCode::SUCCESS;
        for path in args.files {
            let operation = match (
                args.name.as_ref(),
                args.remove.as_ref(),
                args.no_dereference,
            ) {
                (Some(name), _, true) => xattr::set(&path, name, &value),
                (Some(name), _, false) => xattr::set_deref(&path, name, &value),
                (_, Some(name), true) => xattr::remove(&path, name),
                (_, Some(name), false) => xattr::remove_deref(&path, name),
                _ => Err(io::ErrorKind::InvalidInput.into()),
            };
            if let Err(err) = operation {
                eprintln!("setfattr: {}: {err}", path.display());
                result = ExitCode::FAILURE;
            }
        }
        Ok(result)
    })
}
