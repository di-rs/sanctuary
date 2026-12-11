use clap::Parser;
use cli_schema::Schema;

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[command(flatten)]
    options: cli_newlines::Options,
}

fn main() -> std::process::ExitCode {
    Args::run(|| cli_newlines::run(cli_newlines::Direction::FromUnix, &Args::parse().options))
}
