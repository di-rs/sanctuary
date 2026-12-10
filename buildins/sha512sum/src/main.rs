use clap::Parser;
use cli_schema::Schema;

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[command(flatten)]
    options: cli_digest::Options,
}

fn main() -> std::io::Result<std::process::ExitCode> {
    Args::run(|| cli_digest::run::<cli_digest::Sha512>("SHA512", &Args::parse().options))
}
