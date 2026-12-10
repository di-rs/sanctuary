use clap::Parser;
use cli_ownership::{Kind, Options};
use cli_schema::Schema;
use std::process::ExitCode;

#[derive(Parser, Schema)]
#[command(version, about, disable_help_flag = true)]
struct Args {
    #[command(flatten)]
    options: Options,
}

fn main() -> ExitCode {
    Args::run(|| Args::parse().options.execute(Kind::Group))
}
