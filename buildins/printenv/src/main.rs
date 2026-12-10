use clap::Parser;
use cli_env_output::EnvironmentListing;
use cli_schema::Schema;
use std::{
    env,
    ffi::OsString,
    io::{self, Write},
    process::ExitCode,
};

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[arg(short = '0', long, help = "Separate records with NUL")]
    null: bool,
    #[arg(
        value_name = "NAME",
        help = "Print the values of these variables in order"
    )]
    names: Vec<OsString>,
}

fn main() -> io::Result<ExitCode> {
    Args::run(|| {
        let args = Args::parse();
        let delimiter = if args.null { b"\0" } else { b"\n" };
        let mut output = io::BufWriter::new(io::stdout().lock());
        let mut status = ExitCode::SUCCESS;
        if args.names.is_empty() {
            let listing = EnvironmentListing::from_environment(args.null);
            for (name, value) in env::vars_os() {
                listing.write_record(
                    &mut output,
                    name.as_encoded_bytes(),
                    value.as_encoded_bytes(),
                )?;
            }
        } else {
            for name in args.names {
                if let Some(value) = env::var_os(name) {
                    output.write_all(value.as_encoded_bytes())?;
                    output.write_all(delimiter)?;
                } else {
                    status = ExitCode::FAILURE;
                }
            }
        }
        output.flush()?;
        Ok(status)
    })
}
