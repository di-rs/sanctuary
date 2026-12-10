use clap::Parser;
use cli_schema::Schema;

#[derive(Parser, Schema)]
#[command(version, about)]
struct Args {
    #[command(flatten)]
    options: cli_encoding::Options,
}

fn main() -> std::process::ExitCode {
    Args::run(|| {
        cli_encoding::run(
            cli_encoding::Format::Base32,
            &Args::parse().options,
            "base32",
        )
    })
}
